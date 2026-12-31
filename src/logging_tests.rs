use crate::logging::LogState;

    #[test]
    fn log_state_rotates_at_max_size() {
        let dir = std::env::temp_dir().join(format!("simpleiscsi_log_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("server.log");

        let mut state = LogState::open(path.clone()).unwrap();
        state.max_size = 32;
        state.max_files = 3;
        state.write_all(&[b'a'; 20]).unwrap();
        state.write_all(&[b'b'; 20]).unwrap();

        assert!(path.exists());
        assert!(std::path::Path::new(&format!("{}.1", path.display())).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
