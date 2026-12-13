//! Board-specific framebuffer and SSD1680 command stream, testable without ESP-IDF.
#[cfg(any(target_os = "espidf", feature = "adapter-check"))]
pub mod board;
pub mod display;
