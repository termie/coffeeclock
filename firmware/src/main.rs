#[cfg(target_os = "espidf")]
fn main() {
    esp_idf_sys::link_patches();
    let result = (|| {
        let mut board = coffeeclock_firmware::board::MagTag::new()?;
        let config = board.config()?;
        coffeeclock_core::run(&mut board, &config)?;
        Ok::<(), i32>(())
    })();
    // Config-error stop and hardware errors must not cause a reset/sync loop.
    // Do not print parser errors or credentials; the last successful screen remains.
    let _ = result;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

#[cfg(not(target_os = "espidf"))]
fn main() {
    eprintln!("Build with --target xtensa-esp32s2-espidf; this is not a host simulator.");
    std::process::exit(1);
}
