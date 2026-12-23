use std::os::fd::RawFd;

#[derive(Clone, Debug, Default)]
pub struct PickerOpts<'a> {
    pub title: Option<&'a str>,
    pub initial_dir: Option<&'a str>,
    pub parent_win: Option<&'a str>,
    pub directory: bool,
    pub multiple: bool,
    pub modal: bool,
    pub image_filter: bool,
}

#[derive(Debug)]
pub struct Picker {
    pub pipe_fd: RawFd,
    pub pid: i32,
    pub buf: Vec<u8>,
    pub multi: bool,
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

impl Picker {
    pub fn new() -> Self {
        Self {
            pipe_fd: -1,
            pid: -1,
            buf: Vec::new(),
            multi: false,
        }
    }

    pub fn open(&mut self, opts: &PickerOpts<'_>) -> bool {
        let _ = opts;
        false
    }

    pub fn open_dir(&mut self, initial_dir: Option<&str>, parent_win: Option<&str>) -> bool {
        let opts = PickerOpts {
            initial_dir,
            parent_win,
            directory: true,
            ..PickerOpts::default()
        };
        self.open(&opts)
    }

    pub fn open_files(
        &mut self,
        initial_dir: Option<&str>,
        parent_win: Option<&str>,
        multi: bool,
        modal: bool,
    ) -> bool {
        let opts = PickerOpts {
            initial_dir,
            parent_win,
            multiple: multi,
            modal,
            ..PickerOpts::default()
        };
        self.open(&opts)
    }

    pub fn poll(&mut self, out: &mut String) -> bool {
        let _ = out;
        false
    }

    pub fn cancel(&mut self) {}
}

pub fn decode_uri(uri: &str) -> Option<String> {
    let _ = uri;
    None
}
