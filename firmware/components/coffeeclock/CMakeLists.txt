idf_component_register(SRCS "board.c" INCLUDE_DIRS "."
    REQUIRES driver esp_adc esp_wifi esp_event esp_netif nvs_flash esp_timer lwip)
target_compile_options(${COMPONENT_LIB} PRIVATE -Wall -Wextra -Werror)
