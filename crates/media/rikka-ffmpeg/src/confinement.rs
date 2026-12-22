use std::ffi::CStr;

use crate::error::Result;
use crate::options::Options;

const CONTAINERS: &[&str] = &[
    "aac",
    "ac3",
    "aiff",
    "amr",
    "ape",
    "apng",
    "asf",
    "au",
    "av1",
    "avi",
    "caf",
    "dsf",
    "dts",
    "dtshd",
    "dv",
    "eac3",
    "flac",
    "flic",
    "flv",
    "gif",
    "h264",
    "hevc",
    "iff",
    "ivf",
    "loas",
    "m4v",
    "matroska",
    "mjpeg",
    "mov",
    "mp3",
    "mpc",
    "mpc8",
    "mpeg",
    "mpegts",
    "mpegvideo",
    "mxf",
    "nsv",
    "nut",
    "obu",
    "ogg",
    "rm",
    "tak",
    "truehd",
    "tta",
    "vvc",
    "w64",
    "wav",
    "wv",
    "yuv4mpegpipe",
];
const STREAMED: &[&str] = &["hls", "webvtt"];

const NO_PROTOCOLS: &CStr = c"";
const FILE_PROTOCOLS: &CStr = c"file";
const WEB_PROTOCOLS: &CStr = c"http,https,httpproxy,tcp,tls,crypto,data";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Confinement {
    Handed,
    File,
    Web,
}

impl Confinement {
    pub(crate) fn options(self) -> Result<Options> {
        let mut options = Options::new();
        options.set(c"protocol_whitelist", self.protocols())?;
        options.set_text(c"format_whitelist", self.containers())?;
        Ok(options)
    }

    const fn protocols(self) -> &'static CStr {
        match self {
            Confinement::Handed => NO_PROTOCOLS,
            Confinement::File => FILE_PROTOCOLS,
            Confinement::Web => WEB_PROTOCOLS,
        }
    }

    fn containers(self) -> String {
        match self {
            Confinement::Handed | Confinement::File => CONTAINERS.join(","),
            Confinement::Web => [CONTAINERS, STREAMED].concat().join(","),
        }
    }
}
