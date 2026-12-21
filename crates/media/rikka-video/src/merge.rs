use std::path::Path;
use std::ptr;
use std::time::Duration;

use rikka_ffmpeg::avformat::{self, AVStream};
use rikka_ffmpeg::avutil::{self, AVMediaType};
use rikka_ffmpeg::{InputContext, Interrupt, OutputContext, Packet};
use rikka_types::{CancelToken, Locator};
use rikka_video_core::init;

use crate::convert::CopiedStream;
use crate::error::{Error, Result, check};

const PICTURE: i32 = 0;

struct Source {
    input: InputContext,
    stream: i32,
    reached: i64,
    done: bool,
}

impl Source {
    fn open(locator: &Locator, kind: AVMediaType, interrupt: &Interrupt) -> Result<Source> {
        let input = match locator {
            Locator::File(path) => InputContext::open(path)?,
            Locator::Remote(remote) => {
                InputContext::open_remote(remote.url(), remote.headers(), interrupt)?
            }
        };
        let found = unsafe { avformat::avformat_find_stream_info(input.as_ptr(), ptr::null_mut()) };
        check("avformat_find_stream_info", found)?;
        let stream = unsafe {
            avformat::av_find_best_stream(input.as_ptr(), kind, -1, -1, ptr::null_mut(), 0)
        };
        if stream < 0 {
            return Err(Error::NothingToWrite);
        }
        Ok(Source {
            input,
            stream,
            reached: i64::MIN,
            done: false,
        })
    }

    fn stream(&self) -> &AVStream {
        unsafe { &**(*self.input.as_ptr()).streams.add(self.stream as usize) }
    }

    fn start(&self) -> i64 {
        unsafe { (*self.input.as_ptr()).start_time }
    }

    fn next(&mut self, packet: &mut Packet) -> Result<bool> {
        loop {
            if !self.input.read_packet(packet)? {
                self.done = true;
                return Ok(false);
            }
            if packet.stream_index() == self.stream {
                return Ok(true);
            }
            packet.unref();
        }
    }
}

struct Lane {
    source: Source,
    copy: CopiedStream,
}

pub fn merge(
    picture: &Locator,
    sound: &Locator,
    destination: impl AsRef<Path>,
    cancel: &CancelToken,
    mut progress: impl FnMut(Duration),
) -> Result<()> {
    init::ensure()?;
    let interrupt = Interrupt::new();
    let interrupted = interrupt.clone();
    cancel.on_cancel(move || interrupted.interrupt());
    let sources = [
        Source::open(picture, avutil::AVMEDIA_TYPE_VIDEO, &interrupt)?,
        Source::open(sound, avutil::AVMEDIA_TYPE_AUDIO, &interrupt)?,
    ];
    let origin = sources
        .iter()
        .map(Source::start)
        .filter(|start| *start != avutil::AV_NOPTS_VALUE)
        .min()
        .unwrap_or(0);
    let mut output = OutputContext::create(destination.as_ref())?;
    let mut lanes = Vec::with_capacity(sources.len());
    for source in sources {
        let copy = CopiedStream::open(source.stream(), &output, origin)?;
        lanes.push(Lane { source, copy });
    }
    output.write_header(true)?;
    for lane in &mut lanes {
        lane.copy.update_time_base(&output);
    }
    let mut packet = Packet::new()?;
    loop {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let Some(lane) = lanes
            .iter_mut()
            .filter(|lane| !lane.source.done)
            .min_by_key(|lane| lane.source.reached)
        else {
            break;
        };
        if !lane
            .source
            .next(&mut packet)
            .map_err(|error| match cancel.is_cancelled() {
                true => Error::Cancelled,
                false => error,
            })?
        {
            continue;
        }
        if let Some(stamp) = packet.stamp() {
            let micros =
                unsafe { avutil::av_rescale_q(stamp, lane.copy.from, avutil::AV_TIME_BASE_Q) }
                    - origin;
            lane.source.reached = micros;
            if lane.copy.index == PICTURE {
                progress(Duration::from_micros(micros.max(0) as u64));
            }
        }
        lane.copy.write(&mut packet, &mut output)?;
        packet.unref();
    }
    Ok(output.write_trailer()?)
}
