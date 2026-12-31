use super::*;
pub(super) struct SessionTasks {
    pub context: Arc<SessionContext>,
    pub writer_handle: tokio::task::JoinHandle<()>,
    pub write_task: tokio::task::JoinHandle<()>,
    pub idle_handle: tokio::task::JoinHandle<()>,
    pub read_half: OwnedReadHalf,
    pub sess_read0: u64,
    pub sess_write0: u64,
    pub sess_t0: std::time::Instant,
}

impl Session {
    pub(super) async fn start_tasks(self) -> SessionTasks {
        // Destructure self to allow moving out non-copy fields cleanly
        let Session {
            stream,
            peer_addr,
            local_addr,
            client_ip,
            backends,
            is_imagedisk,
            is_super,
            max_recv_data_segment_len,
            max_burst_length,
            first_burst_length,
            max_outstanding_r2t,
            pending_writes,
            exp_cmd_sn,
            max_cmd_sn,
            stats,
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            is_discovery,
            stat_sn,
            ..
        } = self;

        // 3. Split TCP Stream dan Setup Channel
        let (read_half, mut write_half) = stream.into_split();
        let (tx, mut rx) = mpsc::channel::<WriterMessage>(1024);
        let (write_tx, mut write_rx) = mpsc::channel::<DiskWriteJob>(256);

        let cache = Arc::new(SessionCache::new());
        crate::backend_cache::attach_session_cache(&backends, &cache, is_super);

        let client_io = stats.client_handle(&client_ip);
        let context = Arc::new(SessionContext {
            client_ip,
            peer_addr,
            local_addr,
            backends,
            is_imagedisk,
            is_super,
            is_discovery,
            max_recv_data_segment_len,
            max_burst_length,
            first_burst_length,
            max_outstanding_r2t,
            pending_writes: Mutex::new(pending_writes),
            exp_cmd_sn: AtomicU32::new(exp_cmd_sn),
            max_cmd_sn: AtomicU32::new(max_cmd_sn),
            stats: Arc::clone(&stats),
            client_io,
            config,
            throttle_window_start,
            throttle_bytes_this_window,
            cache,
            tx,
            write_tx,
            r2t_ttt_counter: AtomicU32::new(1),
        });
        context.stats.record_session_start(&context.client_ip);

        // Snapshot untuk log per sesi (read/write MB)
        let sess_read0 = context.stats.bytes_read.load(std::sync::atomic::Ordering::Relaxed);
        let sess_write0 = context.stats.bytes_written.load(std::sync::atomic::Ordering::Relaxed);
        let sess_t0 = std::time::Instant::now();

        // 4. Spawn Writer Task
        let context_writer = Arc::downgrade(&context);
        let writer_handle = tokio::spawn(async move {
            let mut local_stat_sn = stat_sn;
            while let Some(msg) = rx.recv().await {
                if let Some(ctx) = context_writer.upgrade() {
                    if let Err(e) = pdu_io::write_message(&mut write_half, &ctx, msg, &mut local_stat_sn).await {
                        info!("Writer task exited: {}", e);
                        break;
                    }
                } else {
                    break;
                }
            }
        });

        let write_context = Arc::clone(&context);
        let write_task = tokio::spawn(async move {
            while let Some(job) = write_rx.recv().await {
                match job {
                    DiskWriteJob::Write { itt, lun_id, lba, num_blocks, buffer, expected_len, fua, exp_data_sn } => {
                        let Some(backend) = write_context.backends.get(&lun_id).cloned() else {
                            let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x05, asc: 0x25, ascq: 0x00 }).await;
                            continue;
                        };
                        let res = tokio::task::spawn_blocking(move || {
                            backend.write_blocks(lba, num_blocks, &buffer)?;
                            if fua { backend.sync()?; }
                            Ok::<(), std::io::Error>(())
                        }).await;
                        match res {
                            Ok(Ok(())) => {
                                let _ = write_context.tx.send(WriterMessage::ScsiResponse {
                                    itt,
                                    status: 0x00,
                                    exp_data_sn,
                                    expected_len: 0,
                                    actual_len: 0,
                                }).await;
                                write_context.stats.record_write_for(&write_context.client_io, write_context.is_imagedisk, expected_len as u64);
                            }
                            Ok(Err(e)) => {
                                error!("Gagal menulis data ke disk LUN {} LBA {}: {}", lun_id, lba, e);
                                let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x03, asc: 0x0C, ascq: 0x00 }).await;
                            }
                            Err(e) => error!("Disk write task panicked: {}", e),
                        }
                    }
                    DiskWriteJob::Sync { itt, lun_id, lun } => {
                        let Some(backend) = write_context.backends.get(&lun_id).cloned() else {
                            let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x05, asc: 0x25, ascq: 0x00 }).await;
                            continue;
                        };
                        let res = tokio::task::spawn_blocking(move || backend.sync()).await;
                        match res {
                            Ok(Ok(())) => {
                                let _ = write_context.tx.send(WriterMessage::ScsiResponse { itt, status: 0x00, exp_data_sn: 0, expected_len: 0, actual_len: 0 }).await;
                            }
                            Ok(Err(e)) => {
                                error!("Gagal sinkronisasi cache LUN {}: {}", lun, e);
                                let _ = write_context.tx.send(WriterMessage::CheckCondition { itt, key: 0x03, asc: 0x0C, ascq: 0x00 }).await;
                            }
                            Err(e) => error!("Sync task panicked: {}", e),
                        }
                    }
                    DiskWriteJob::Flush { done } => {
                        let backends = write_context.backends.clone();
                        let res = tokio::task::spawn_blocking(move || crate::backend_cache::flush_backends(&backends)).await;
                        let msg = match res {
                            Ok(Ok(())) => Ok(()),
                            Ok(Err(e)) => Err(e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = done.send(msg);
                    }
                    DiskWriteJob::Shutdown { done } => {
                        let backends = write_context.backends.clone();
                        let res = tokio::task::spawn_blocking(move || crate::backend_cache::flush_backends(&backends)).await;
                        let msg = match res {
                            Ok(Ok(())) => Ok(()),
                            Ok(Err(e)) => Err(e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = done.send(msg);
                        break;
                    }
                }
            }
        });

        let idle_context = Arc::downgrade(&context);
        let idle_handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                ticker.tick().await;
                let Some(ctx) = idle_context.upgrade() else { break; };
                if !ctx.cache.should_idle_flush() {
                    continue;
                }
                let (done_tx, done_rx) = tokio::sync::oneshot::channel();
                if ctx.write_tx.send(DiskWriteJob::Flush { done: done_tx }).await.is_err() {
                    break;
                }
                if let Ok(Err(e)) = done_rx.await {
                    error!("Idle flush cache gagal: {}", e);
                }
            }
        });
        SessionTasks {
            context,
            writer_handle,
            write_task,
            idle_handle,
            read_half,
            sess_read0,
            sess_write0,
            sess_t0,
        }
    }
}
