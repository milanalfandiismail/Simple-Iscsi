#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod backend;
mod writeback_gamedisk;
mod writeback_alloc;
mod writeback_imagedisk;
mod writeback_personal;
mod writeback_cleanup;
mod writeback_lifecycle;
mod writeback_super;
mod pdu;
mod cache;
mod ccboot_cmd;
mod backend_cache;
mod scsi_gamedisk;
mod scsi_imagedisk;
mod server;
pub mod fs_utils;
mod session;
mod config;
mod personal_disk;
mod pxe_rename;
mod vhd;
mod vhd_merge;
mod netboot;
mod stats;
mod config_manager;
mod server_api;
mod api;
mod service_manager;
mod native_picker;
mod tray;

mod app;
use backend::Backend;
use std::fs;
use std::io::Write;
use std::sync::Arc;
use tracing::{info, error};
use std::collections::HashMap;
use config_manager::SharedConfig;
mod logging;
#[cfg(test)]
mod logging_tests;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run().await
}
