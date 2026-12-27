#![cfg_attr(not(test), no_std, no_main)]

mod engine;
#[cfg(all(desktop, windows, not(test)))]
mod winrt;

#[cfg(all(not(test), not(desktop)))]
mod cli;

#[cfg(any(desktop, test))]
#[cfg_attr(test, allow(dead_code))]
mod desktop;
