//! Minimal V4L2 video capture: MJPEG frames through memory-mapped buffers.
//!
//! Written against the kernel interface directly so the build needs no
//! system library. The structures match `linux/videodev2.h` on 64-bit Linux.

use std::ffi::{c_ulong, c_void, CString};
use std::io;
use std::mem::size_of;
use std::os::fd::RawFd;
use std::ptr;

const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const PIX_FMT_MJPEG: u32 = u32::from_le_bytes(*b"MJPG");
const BUFFER_COUNT: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    private: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

#[repr(C)]
union FormatUnion {
    pix: PixFormat,
    raw: [u8; 200],
    // The kernel union holds pointers, which sets its alignment.
    _align: *mut c_void,
}

#[repr(C)]
struct Format {
    kind: u32,
    fmt: FormatUnion,
}

#[repr(C)]
struct StreamParm {
    kind: u32,
    capability: u32,
    capturemode: u32,
    numerator: u32,
    denominator: u32,
    extendedmode: u32,
    readbuffers: u32,
    reserved: [u32; 4],
    padding: [u8; 160],
}

#[repr(C)]
struct RequestBuffers {
    count: u32,
    kind: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
struct Timecode {
    kind: u32,
    flags: u32,
    frames: u8,
    seconds: u8,
    minutes: u8,
    hours: u8,
    userbits: [u8; 4],
}

#[repr(C)]
struct Buffer {
    index: u32,
    kind: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: Timecode,
    sequence: u32,
    memory: u32,
    /// Union in the kernel; for memory-mapped buffers the low 32 bits are the offset.
    m: c_ulong,
    length: u32,
    reserved2: u32,
    request_fd: i32,
}

const _: () = assert!(size_of::<Format>() == 208);
const _: () = assert!(size_of::<StreamParm>() == 204);
const _: () = assert!(size_of::<RequestBuffers>() == 20);
const _: () = assert!(size_of::<Buffer>() == 88);

const WRITE: c_ulong = 1;
const READ: c_ulong = 2;

const fn request(direction: c_ulong, number: c_ulong, size: usize) -> c_ulong {
    (direction << 30) | ((size as c_ulong) << 16) | ((b'V' as c_ulong) << 8) | number
}

const VIDIOC_S_FMT: c_ulong = request(READ | WRITE, 5, size_of::<Format>());
const VIDIOC_REQBUFS: c_ulong = request(READ | WRITE, 8, size_of::<RequestBuffers>());
const VIDIOC_QUERYBUF: c_ulong = request(READ | WRITE, 9, size_of::<Buffer>());
const VIDIOC_QBUF: c_ulong = request(READ | WRITE, 15, size_of::<Buffer>());
const VIDIOC_DQBUF: c_ulong = request(READ | WRITE, 17, size_of::<Buffer>());
const VIDIOC_STREAMON: c_ulong = request(WRITE, 18, size_of::<i32>());
const VIDIOC_STREAMOFF: c_ulong = request(WRITE, 19, size_of::<i32>());
const VIDIOC_S_PARM: c_ulong = request(READ | WRITE, 22, size_of::<StreamParm>());

fn ioctl<T>(fd: RawFd, request: c_ulong, argument: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: every request above is paired with the structure the kernel expects.
        let result = unsafe { libc::ioctl(fd, request, argument as *mut T) };
        if result == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn empty_buffer(index: u32) -> Buffer {
    // SAFETY: the structure is plain data and all-zero is a valid value.
    let mut buffer: Buffer = unsafe { std::mem::zeroed() };
    buffer.index = index;
    buffer.kind = BUF_TYPE_VIDEO_CAPTURE;
    buffer.memory = MEMORY_MMAP;
    buffer
}

struct Mapping {
    start: *mut c_void,
    length: usize,
}

/// An open camera that is streaming MJPEG frames.
pub struct Capture {
    fd: RawFd,
    mappings: Vec<Mapping>,
    streaming: bool,
}

impl Capture {
    /// Opens the device and starts streaming at the closest size and rate it supports.
    pub fn start(device: &str, width: u32, height: u32, fps: u32) -> io::Result<Self> {
        let path = CString::new(device).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: the path is a valid C string.
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // From here on `Drop` closes the descriptor on every error path.
        let mut capture = Self {
            fd,
            mappings: Vec::new(),
            streaming: false,
        };

        let mut format = Format {
            kind: BUF_TYPE_VIDEO_CAPTURE,
            fmt: FormatUnion { raw: [0; 200] },
        };
        format.fmt.pix = PixFormat {
            width,
            height,
            pixelformat: PIX_FMT_MJPEG,
            field: 0,
            bytesperline: 0,
            sizeimage: 0,
            colorspace: 0,
            private: 0,
            flags: 0,
            ycbcr_enc: 0,
            quantization: 0,
            xfer_func: 0,
        };
        ioctl(fd, VIDIOC_S_FMT, &mut format)?;
        // SAFETY: the kernel filled the `pix` member for a capture format.
        if unsafe { format.fmt.pix.pixelformat } != PIX_FMT_MJPEG {
            return Err(io::Error::other("the camera does not offer MJPEG video"));
        }

        let mut parm = StreamParm {
            kind: BUF_TYPE_VIDEO_CAPTURE,
            capability: 0,
            capturemode: 0,
            numerator: 1,
            denominator: fps,
            extendedmode: 0,
            readbuffers: 0,
            reserved: [0; 4],
            padding: [0; 160],
        };
        // The frame rate is a preference: the stream works without it.
        let _ = ioctl(fd, VIDIOC_S_PARM, &mut parm);

        let mut buffers = RequestBuffers {
            count: BUFFER_COUNT,
            kind: BUF_TYPE_VIDEO_CAPTURE,
            memory: MEMORY_MMAP,
            capabilities: 0,
            flags: 0,
            reserved: [0; 3],
        };
        ioctl(fd, VIDIOC_REQBUFS, &mut buffers)?;

        for index in 0..buffers.count {
            let mut buffer = empty_buffer(index);
            ioctl(fd, VIDIOC_QUERYBUF, &mut buffer)?;
            let length = buffer.length as usize;
            // SAFETY: offset and length come from the kernel for this descriptor.
            let start = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    length,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    fd,
                    (buffer.m & 0xffff_ffff) as libc::off_t,
                )
            };
            if start == libc::MAP_FAILED {
                return Err(io::Error::last_os_error());
            }
            capture.mappings.push(Mapping { start, length });
            ioctl(fd, VIDIOC_QBUF, &mut buffer)?;
        }

        let mut kind = BUF_TYPE_VIDEO_CAPTURE as i32;
        ioctl(fd, VIDIOC_STREAMON, &mut kind)?;
        capture.streaming = true;
        Ok(capture)
    }

    /// Waits up to `timeout_ms` for a frame and passes its bytes to `handle`.
    /// Returns `Ok(false)` if no frame arrived in time.
    pub fn next_frame(&mut self, timeout_ms: i32, handle: impl FnOnce(&[u8])) -> io::Result<bool> {
        let mut poll = libc::pollfd {
            fd: self.fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `poll` points to one valid structure.
        let ready = unsafe { libc::poll(&mut poll, 1, timeout_ms) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            return if error.kind() == io::ErrorKind::Interrupted {
                Ok(false)
            } else {
                Err(error)
            };
        }
        if ready == 0 {
            return Ok(false);
        }

        let mut buffer = empty_buffer(0);
        match ioctl(self.fd, VIDIOC_DQBUF, &mut buffer) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(error) => return Err(error),
        }

        if let Some(mapping) = self.mappings.get(buffer.index as usize) {
            let length = (buffer.bytesused as usize).min(mapping.length);
            // SAFETY: the mapping is alive and the kernel does not touch the
            // buffer until it is queued again below.
            let data = unsafe { std::slice::from_raw_parts(mapping.start as *const u8, length) };
            handle(data);
        }
        ioctl(self.fd, VIDIOC_QBUF, &mut buffer)?;
        Ok(true)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if self.streaming {
            let mut kind = BUF_TYPE_VIDEO_CAPTURE as i32;
            let _ = ioctl(self.fd, VIDIOC_STREAMOFF, &mut kind);
        }
        for mapping in &self.mappings {
            // SAFETY: each mapping was created by `mmap` with this length.
            unsafe { libc::munmap(mapping.start, mapping.length) };
        }
        // SAFETY: the descriptor is owned by this value and closed once.
        unsafe { libc::close(self.fd) };
    }
}
