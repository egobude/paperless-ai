#![forbid(unsafe_code)]

pub mod api;
pub mod app;
pub mod icons;
pub mod state;
pub mod view;

pub use app::start;

rune::android_main!(app::start);
