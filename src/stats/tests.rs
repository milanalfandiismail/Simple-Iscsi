    use super::*;

    #[test]
    fn test_record_io_keeps_global_disk_breakdown() {
        let stats = ServerStats::new();
        stats.record_read("10.0.0.2", true, 1024);
        stats.record_read("10.0.0.2", false, 2048);
        stats.record_write("10.0.0.2", true, 4096);
        stats.record_write("10.0.0.2", false, 8192);
        assert_eq!(stats.imagedisk_bytes_read.load(Ordering::Relaxed), 1024);
        assert_eq!(stats.gamedisk_bytes_read.load(Ordering::Relaxed), 2048);
        assert_eq!(stats.imagedisk_bytes_written.load(Ordering::Relaxed), 4096);
        assert_eq!(stats.gamedisk_bytes_written.load(Ordering::Relaxed), 8192);
    }

    #[test]
    fn test_record_session_start_and_end_lifecycle() {
        let stats = ServerStats::new();
        assert_eq!(stats.active_sessions.load(Ordering::Relaxed), 0);

        // Start session 1 (ImageDisk)
        stats.record_session_start("192.168.1.100");
        assert_eq!(stats.active_sessions.load(Ordering::Relaxed), 1);
        {
            let c = stats.client_stats.get("192.168.1.100").unwrap();
            assert_eq!(c.active_sessions.load(Ordering::Relaxed), 1);
            assert!(c.session_start_time.lock().is_some());
        }

        // Start session 2 from same client (GameDisk)
        stats.record_session_start("192.168.1.100");
        assert_eq!(stats.active_sessions.load(Ordering::Relaxed), 2);
        {
            let c = stats.client_stats.get("192.168.1.100").unwrap();
            assert_eq!(c.active_sessions.load(Ordering::Relaxed), 2);
        }

        // Disconnect GameDisk
        stats.record_session_end("192.168.1.100");
        assert_eq!(stats.active_sessions.load(Ordering::Relaxed), 1);
        {
            let c = stats.client_stats.get("192.168.1.100").unwrap();
            assert_eq!(c.active_sessions.load(Ordering::Relaxed), 1);
            assert!(c.session_start_time.lock().is_some(), "Client still online via ImageDisk");
        }

        // Disconnect ImageDisk (last session)
        stats.record_session_end("192.168.1.100");
        assert_eq!(stats.active_sessions.load(Ordering::Relaxed), 0);
        {
            let c = stats.client_stats.get("192.168.1.100").unwrap();
            assert_eq!(c.active_sessions.load(Ordering::Relaxed), 0);
            assert!(c.session_start_time.lock().is_none(), "Client session ended, offline");
            assert!(c.last_session_duration.lock().is_some());
        }
    }
