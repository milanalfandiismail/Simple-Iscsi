use std::io::Write;

pub struct LogState {
    pub path: std::path::PathBuf,
    pub file: Option<std::fs::File>,
    pub bytes: u64,
    pub max_size: u64,
    pub max_files: usize,
}

impl LogState {
    pub fn open(path: std::path::PathBuf) -> std::io::Result<Self> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            path,
            file: Some(file),
            bytes,
            max_size: 512 * 1024,
            max_files: 3,
        })
    }

    pub fn rotate(&mut self) -> std::io::Result<()> {
        self.file.take();
        let base = self.path.to_string_lossy().to_string();
        let max = self.max_files.max(2);
        let _ = std::fs::remove_file(format!("{}.{}", base, max - 1));
        for i in (1..max - 1).rev() {
            let from = format!("{}.{}", base, i);
            let to = format!("{}.{}", base, i + 1);
            if std::path::Path::new(&from).exists() {
                let _ = std::fs::rename(&from, &to);
            }
        }
        let _ = std::fs::rename(&base, format!("{}.1", base));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.file = Some(file);
        self.bytes = 0;
        Ok(())
    }

    pub fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        if self.bytes.saturating_add(buf.len() as u64) > self.max_size {
            self.rotate()?;
        }
        if let Some(file) = self.file.as_mut() {
            file.write_all(buf)?;
            self.bytes = self.bytes.saturating_add(buf.len() as u64);
        }
        Ok(())
    }

    pub fn flush(&mut self) -> std::io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
        }
        Ok(())
    }
}

pub struct LogWriter {
    pub state: std::sync::Arc<std::sync::Mutex<LogState>>,
    pub console: bool,
}

impl std::io::Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.console {
            let _ = std::io::stdout().write_all(buf);
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.console {
            let _ = std::io::stdout().flush();
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.flush()
    }
}
