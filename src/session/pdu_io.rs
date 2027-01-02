use crate::pdu::{self, Pdu, OP_SCSI_RESP, OP_DATA_IN, OP_R2T, OP_NOP_IN};
use crate::scsi_gamedisk::ScsiResult;
use crate::session::{SessionContext, WriterMessage};
use tokio::io::AsyncWriteExt;
use tokio::net::tcp::OwnedWriteHalf;
use std::sync::Arc;

mod message;
mod context;
pub use message::write_message;

#[cfg(test)]
mod tests;
