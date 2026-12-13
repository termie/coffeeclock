// ESP-IDF 5.5 hardware boundary. All application policy lives in coffeeclock-core.
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#include <sys/time.h>
#include "driver/gpio.h"
#include "driver/rtc_io.h"
#include "driver/spi_master.h"
#include "esp_adc/adc_oneshot.h"
#include "esp_adc/adc_cali.h"
#include "esp_adc/adc_cali_scheme.h"
#include "esp_attr.h"
#include "esp_event.h"
#include "esp_netif.h"
#include "esp_netif_sntp.h"
#include "esp_rom_sys.h"
#include "esp_sleep.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/event_groups.h"
#include "freertos/task.h"
#include "freertos/queue.h"
#include "nvs.h"
#include "nvs_flash.h"

#define TRY(expr) do { esp_err_t e = (expr); if (e != ESP_OK) return e; } while (0)
#define BUTTONS ((1ULL << 15) | (1ULL << 11))
static RTC_DATA_ATTR uint8_t retained[19];
static spi_device_handle_t display_spi;
static EventGroupHandle_t network_events;
static bool network_ready;

int cc_init(void) {
    // Capture wake cause separately; deinit RTC routing before reading digital buttons.
    rtc_gpio_deinit(GPIO_NUM_15);
    rtc_gpio_deinit(GPIO_NUM_11);
    gpio_config_t buttons = { .pin_bit_mask = BUTTONS, .mode = GPIO_MODE_INPUT,
        .pull_up_en = GPIO_PULLUP_ENABLE, .intr_type = GPIO_INTR_DISABLE };
    TRY(gpio_config(&buttons));
    TRY(gpio_reset_pin(GPIO_NUM_16)); // speaker has its own external pull-down
    TRY(gpio_set_pull_mode(GPIO_NUM_16, GPIO_FLOATING));
    TRY(gpio_set_direction(GPIO_NUM_21, GPIO_MODE_OUTPUT));
    TRY(gpio_set_level(GPIO_NUM_21, 1)); // inverted NeoPixel power, disabled
    return ESP_OK;
}
int cc_wake(void) {
    if (esp_reset_reason() != ESP_RST_DEEPSLEEP) return 0;
    esp_sleep_wakeup_cause_t cause = esp_sleep_get_wakeup_cause();
    if (cause == ESP_SLEEP_WAKEUP_EXT1) {
        uint64_t status = esp_sleep_get_ext1_wakeup_status();
        if (status & (1ULL << 11)) return 3; // simultaneous buttons: lowest GPIO wins
        if (status & (1ULL << 15)) return 2;
    }
    return cause == ESP_SLEEP_WAKEUP_TIMER ? 1 : 4;
}
void cc_read_state(uint8_t *out) { memcpy(out, retained, sizeof(retained)); }
void cc_write_state(const uint8_t *in) { memcpy(retained, in, sizeof(retained)); }
int64_t cc_time(void) { struct timeval tv; gettimeofday(&tv, NULL); return tv.tv_sec; }
int64_t cc_millis(void) { return esp_timer_get_time() / 1000; }
void cc_delay(uint32_t ms) { vTaskDelay(pdMS_TO_TICKS(ms) ? pdMS_TO_TICKS(ms) : 1); }
int cc_buttons(void) {
    return (!gpio_get_level(GPIO_NUM_15) ? 1 : 0) | (!gpio_get_level(GPIO_NUM_11) ? 2 : 0);
}
int cc_busy(void) { return gpio_get_level(GPIO_NUM_5); }

// Match keypad.Keys: scan every 20ms and queue changes independently of the
// 50ms display-busy loop, so short presses are not lost between Rust polls.
static QueueHandle_t key_events;
static esp_timer_handle_t key_timer;
static uint8_t key_previous;
static void scan_keys(void *argument) {
    (void)argument;
    uint8_t mask = cc_buttons();
    if (mask != key_previous) {
        if (xQueueSend(key_events, &mask, 0) != pdTRUE) {
            uint8_t discarded;
            xQueueReceive(key_events, &discarded, 0);
            xQueueSend(key_events, &mask, 0); // retain the latest event on overflow
        }
        key_previous = mask;
    }
}
int cc_keys_begin(void) {
    if (!key_events) key_events = xQueueCreate(64, sizeof(uint8_t));
    if (!key_events) return ESP_ERR_NO_MEM;
    xQueueReset(key_events);
    key_previous = 0;
    scan_keys(NULL);
    esp_timer_create_args_t args = { .callback = scan_keys, .name = "coffeeclock-keys" };
    TRY(esp_timer_create(&args, &key_timer));
    esp_err_t result = esp_timer_start_periodic(key_timer, 20000);
    if (result != ESP_OK) { esp_timer_delete(key_timer); key_timer = NULL; }
    return result;
}
int cc_keys_next(void) {
    uint8_t mask;
    return xQueueReceive(key_events, &mask, 0) == pdTRUE ? mask : -1;
}
int cc_keys_end(void) {
    if (!key_timer) return ESP_OK;
    esp_err_t result = esp_timer_stop(key_timer);
    esp_err_t deleted = esp_timer_delete(key_timer);
    key_timer = NULL;
    // Queue storage survives until reboot, including any in-flight timer callback.
    return result == ESP_OK ? deleted : result;
}

// Dedicated read-only settings partition. Never format or erase an existing partition.
int cc_settings(uint8_t *out, size_t *length) {
    TRY(nvs_flash_init_partition("cc_config"));
    nvs_handle_t handle;
    TRY(nvs_open_from_partition("cc_config", "coffeeclock", NVS_READONLY, &handle));
    esp_err_t result = nvs_get_blob(handle, "settings", out, length);
    nvs_close(handle);
    return result;
}

static void network_event(void *arg, esp_event_base_t base, int32_t id, void *data) {
    (void)arg; (void)data;
    if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) xEventGroupSetBits(network_events, 1);
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) xEventGroupSetBits(network_events, 2);
}
static int network_init(void) {
    if (network_ready) return ESP_OK;
    TRY(nvs_flash_init()); // no automatic erase on NVS errors
    TRY(esp_netif_init());
    TRY(esp_event_loop_create_default());
    if (!esp_netif_create_default_wifi_sta()) return ESP_ERR_NO_MEM;
    network_events = xEventGroupCreate();
    if (!network_events) return ESP_ERR_NO_MEM;
    TRY(esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, network_event, NULL));
    TRY(esp_event_handler_register(WIFI_EVENT, WIFI_EVENT_STA_DISCONNECTED, network_event, NULL));
    network_ready = true;
    return ESP_OK;
}
int cc_sync(const char *ssid, const char *password) {
    if (strlen(ssid) > 32 || strlen(password) > 64) return ESP_ERR_INVALID_ARG;
    TRY(network_init()); // creates interfaces, not radio
    wifi_init_config_t init = WIFI_INIT_CONFIG_DEFAULT();
    TRY(esp_wifi_init(&init));
    bool started = false, sntp = false;
    esp_err_t result;
    wifi_config_t config = {0};
    memcpy(config.sta.ssid, ssid, strlen(ssid));
    memcpy(config.sta.password, password, strlen(password));
    // Never persist credentials into the default NVS partition.
    if ((result = esp_wifi_set_storage(WIFI_STORAGE_RAM)) != ESP_OK) goto cleanup;
    if ((result = esp_wifi_set_mode(WIFI_MODE_STA)) != ESP_OK) goto cleanup;
    if ((result = esp_wifi_set_config(WIFI_IF_STA, &config)) != ESP_OK) goto cleanup;
    xEventGroupClearBits(network_events, 3);
    if ((result = esp_wifi_start()) != ESP_OK) goto cleanup;
    started = true;
    if ((result = esp_wifi_connect()) != ESP_OK) goto cleanup;
    EventBits_t bits = xEventGroupWaitBits(network_events, 3, pdTRUE, pdFALSE, pdMS_TO_TICKS(20000));
    if (!(bits & 1)) { result = ESP_ERR_TIMEOUT; goto cleanup; }
    // IDF's DNS/SNTP runs asynchronously; the whole sync wait is bounded, including DNS.
    // Immediate mode sets the RTC-backed system clock; no service survives this call.
    esp_sntp_config_t ntp = ESP_NETIF_SNTP_DEFAULT_CONFIG("pool.ntp.org");
    ntp.smooth_sync = false;
    if ((result = esp_netif_sntp_init(&ntp)) != ESP_OK) goto cleanup;
    sntp = true;
    result = esp_netif_sntp_sync_wait(pdMS_TO_TICKS(15000));
cleanup:
    if (sntp) esp_netif_sntp_deinit();
    if (started) {
        esp_wifi_disconnect();
        esp_err_t stop = esp_wifi_stop();
        if (result == ESP_OK) result = stop;
    }
    esp_err_t deinit = esp_wifi_deinit();
    return result == ESP_OK ? deinit : result;
}

int cc_battery_mv(void) {
    adc_oneshot_unit_handle_t adc;
    adc_cali_handle_t calibration = NULL;
    adc_oneshot_unit_init_cfg_t unit = { .unit_id = ADC_UNIT_1 };
    if (adc_oneshot_new_unit(&unit, &adc) != ESP_OK) return -1;
    adc_oneshot_chan_cfg_t channel = { .atten = ADC_ATTEN_DB_12, .bitwidth = ADC_BITWIDTH_13 };
    int mv = -1, a, b;
    adc_cali_line_fitting_config_t cal = { .unit_id = ADC_UNIT_1,
        .atten = ADC_ATTEN_DB_12, .bitwidth = ADC_BITWIDTH_13 };
    if (adc_oneshot_config_channel(adc, ADC_CHANNEL_3, &channel) != ESP_OK) goto cleanup;
    if (adc_cali_create_scheme_line_fitting(&cal, &calibration) != ESP_OK) goto cleanup;
    if (adc_oneshot_read(adc, ADC_CHANNEL_3, &a) != ESP_OK) goto cleanup;
    if (adc_oneshot_read(adc, ADC_CHANNEL_3, &b) != ESP_OK) goto cleanup;
    if (adc_cali_raw_to_voltage(calibration, (a + b) / 2, &mv) != ESP_OK) mv = -1;
cleanup:
    if (calibration) adc_cali_delete_scheme_line_fitting(calibration);
    adc_oneshot_del_unit(adc);
    return mv < 0 ? -1 : mv * 2;
}

// Match CircuitPython 11 panel detection: SSD1680 reads back on MOSI35, not MISO37.
int cc_display_init(void) {
    if (display_spi) return ESP_OK;
    const int pins[] = {35, 36, 8, 7, 6};
    for (unsigned i = 0; i < sizeof(pins)/sizeof(pins[0]); ++i) {
        TRY(gpio_reset_pin(pins[i]));
        TRY(gpio_set_direction(pins[i], GPIO_MODE_OUTPUT));
        TRY(gpio_set_level(pins[i], 0));
    }
    esp_rom_delay_us(200);
    gpio_set_level(6, 1);
    cc_delay(10);
    for (int bit = 7; bit >= 0; --bit) {
        gpio_set_level(35, (0x2e >> bit) & 1);
        gpio_set_level(36, 1); esp_rom_delay_us(1);
        gpio_set_level(36, 0); esp_rom_delay_us(1);
    }
    gpio_set_direction(35, GPIO_MODE_INPUT);
    gpio_set_pull_mode(35, GPIO_PULLUP_ONLY);
    gpio_set_level(7, 1);
    uint8_t id = 0;
    for (int bit = 0; bit < 8; ++bit) {
        id = (id << 1) | gpio_get_level(35);
        gpio_set_level(36, 1); esp_rom_delay_us(1);
        gpio_set_level(36, 0); esp_rom_delay_us(1);
    }
    gpio_set_level(8, 1);
    if (id == 0xff) return ESP_ERR_NOT_SUPPORTED; // do not drive an IL0373 with SSD1680 commands
    gpio_set_pull_mode(35, GPIO_FLOATING);
    gpio_set_direction(35, GPIO_MODE_OUTPUT);
    TRY(gpio_set_direction(5, GPIO_MODE_INPUT));
    spi_bus_config_t bus = { .mosi_io_num = 35, .miso_io_num = -1, .sclk_io_num = 36,
        .quadwp_io_num = -1, .quadhd_io_num = -1, .max_transfer_sz = 4736 };
    TRY(spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_DISABLED));
    spi_device_interface_config_t device = { .clock_speed_hz = 4000000, .mode = 0,
        .spics_io_num = -1, .queue_size = 1 };
    TRY(spi_bus_add_device(SPI2_HOST, &device, &display_spi));
    return id == 0 ? 0 : 8; // success returns panel's physical column offset
}
int cc_display_reset(void) {
    TRY(gpio_set_level(6, 0)); esp_rom_delay_us(200);
    TRY(gpio_set_level(6, 1)); cc_delay(10);
    return ESP_OK;
}
static int transmit(const uint8_t *data, size_t length) {
    // Non-DMA polling transactions have a 64-byte FIFO limit.
    while (length) {
        size_t count = length > 64 ? 64 : length;
        spi_transaction_t transaction = { .length = count * 8, .tx_buffer = data };
        TRY(spi_device_polling_transmit(display_spi, &transaction));
        length -= count; data += count;
    }
    return ESP_OK;
}
int cc_command(uint8_t command, const uint8_t *data, size_t length) {
    gpio_set_level(8, 0); gpio_set_level(7, 0);
    esp_err_t result = transmit(&command, 1);
    if (result == ESP_OK && length) {
        gpio_set_level(7, 1);
        result = transmit(data, length);
    }
    gpio_set_level(8, 1);
    return result;
}
int cc_sleep(uint64_t seconds) {
    TRY(esp_sleep_disable_wakeup_source(ESP_SLEEP_WAKEUP_ALL));
    const int pins[] = {11, 15};
    for (unsigned i = 0; i < 2; ++i) {
        TRY(rtc_gpio_init(pins[i]));
        TRY(rtc_gpio_set_direction(pins[i], RTC_GPIO_MODE_INPUT_ONLY));
        TRY(rtc_gpio_pullup_en(pins[i]));
        TRY(rtc_gpio_pulldown_dis(pins[i]));
    }
    TRY(esp_sleep_pd_config(ESP_PD_DOMAIN_RTC_PERIPH, ESP_PD_OPTION_ON));
    TRY(esp_sleep_enable_ext1_wakeup_io(BUTTONS, ESP_EXT1_WAKEUP_ANY_LOW));
    if (seconds > UINT64_MAX / 1000000) seconds = UINT64_MAX / 1000000;
    TRY(esp_sleep_enable_timer_wakeup(seconds * 1000000));
    esp_deep_sleep_start();
    return ESP_FAIL;
}
