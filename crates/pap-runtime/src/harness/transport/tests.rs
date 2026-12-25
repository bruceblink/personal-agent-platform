use super::*;
use rustix::pipe::{pipe_with, PipeFlags};

struct Peer {
    input: File,
    output: File,
    errors: File,
}

fn fixture(limits: TransportLimits) -> (StdioTransport, Peer) {
    let (input, stdin) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).unwrap();
    let (stdout, output) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).unwrap();
    let (stderr, errors) = pipe_with(PipeFlags::CLOEXEC | PipeFlags::NONBLOCK).unwrap();
    let pump = StdioTransport::new(stdin, stdout, stderr, limits).unwrap();
    (
        pump,
        Peer {
            input: input.into(),
            output: output.into(),
            errors: errors.into(),
        },
    )
}

const REPLY: &[u8] = b"{\"id\":1,\"result\":{}}\n";
const LARGE_REPLY_FRAMES: usize = 9;

fn large_reply_stream(target_bytes: usize) -> Vec<u8> {
    const PREFIX: &[u8] = b"{\"id\":1,\"result\":\"";
    const SUFFIX: &[u8] = b"\"}\n";

    let base_frame_bytes = target_bytes / LARGE_REPLY_FRAMES;
    let remainder = target_bytes % LARGE_REPLY_FRAMES;
    let mut stream = Vec::with_capacity(target_bytes);
    for index in 0..LARGE_REPLY_FRAMES {
        let frame_bytes = base_frame_bytes + usize::from(index < remainder);
        assert!(frame_bytes > PREFIX.len() + SUFFIX.len());
        assert!(frame_bytes - 1 <= MAX_FRAME_BYTES);
        stream.extend_from_slice(PREFIX);
        stream.resize(
            stream.len() + frame_bytes - PREFIX.len() - SUFFIX.len(),
            b'a',
        );
        stream.extend_from_slice(SUFFIX);
    }
    assert_eq!(stream.len(), target_bytes);
    stream
}

fn nonblocking_writer(output: File, bytes: Vec<u8>) -> std::thread::JoinHandle<io::Result<()>> {
    std::thread::spawn(move || {
        let mut output = output;
        let mut offset = 0;
        while offset < bytes.len() {
            match output.write(&bytes[offset..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(written) => offset += written,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    std::thread::yield_now();
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    })
}

fn eight_mib_stdout_limits() -> TransportLimits {
    TransportLimits {
        stdout_bytes: MAX_STDOUT_BYTES,
        decode: DecodeLimits {
            stream_bytes: MAX_STDOUT_BYTES,
            ..DecodeLimits::default()
        },
        ..TransportLimits::default()
    }
}

#[test]
fn reads_both_streams_and_writes_one_queued_frame() {
    let (mut pump, mut peer) = fixture(TransportLimits::default());
    pump.enqueue(REPLY.to_vec()).unwrap();
    peer.output.write_all(REPLY).unwrap();
    peer.errors.write_all(b"warning").unwrap();
    let batch = pump.pump().unwrap();
    assert_eq!(batch.frames.len(), 1);
    assert_eq!(batch.written, REPLY.len());
    assert_eq!(pump.stderr_bytes(), 7);
    assert_eq!(pump.pending_bytes(), 0);
    let mut buf = [0; REPLY.len()];
    peer.input.read_exact(&mut buf).unwrap();
    assert_eq!(&buf, REPLY);
}

#[test]
fn fragmented_output_and_clean_eof_are_reported_separately() {
    let (mut pump, mut peer) = fixture(TransportLimits::default());
    peer.output.write_all(&REPLY[..5]).unwrap();
    assert!(pump.pump().unwrap().frames.is_empty());
    peer.output.write_all(&REPLY[5..]).unwrap();
    drop(peer.output);
    drop(peer.errors);
    let batch = pump.pump().unwrap();
    assert_eq!(batch.frames.len(), 1);
    assert!(batch.stderr_eof);
    assert!(!batch.stdout_eof);
    assert!(pump.pump().unwrap().stdout_eof);
    assert!(pump.is_drained());
    assert!(matches!(pump.pump(), Err(TransportError::Drained)));
    assert_eq!(
        pump.enqueue(REPLY.to_vec()),
        Err(TransportError::InputClosed)
    );
    pump.close_input().unwrap();
    let mut buf = [0; 1];
    assert_eq!(peer.input.read(&mut buf).unwrap(), 0);
}

#[test]
fn partial_write_keeps_allocation_accounted_until_drained() {
    let (mut pump, mut peer) = fixture(TransportLimits::default());
    let mut bytes = vec![b' '; MAX_PENDING_INPUT_BYTES];
    *bytes.last_mut().unwrap() = b'\n';
    pump.enqueue(bytes.clone()).unwrap();
    assert_eq!(pump.close_input(), Err(TransportError::PendingInput));
    let mut received = Vec::new();
    let mut buf = [0; CHUNK];
    let start = pump.pump().unwrap();
    assert!(start.written > 0 && start.written < bytes.len());
    assert_eq!(pump.pending_bytes(), bytes.len());
    assert_eq!(pump.enqueue(REPLY.to_vec()), Err(TransportError::QueueFull));
    for _ in 0..1024 {
        loop {
            match peer.input.read(&mut buf) {
                Ok(n) if n > 0 => received.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                other => panic!("unexpected read: {other:?}"),
            }
        }
        if pump.pending_bytes() == 0 {
            break;
        }
        pump.pump().unwrap();
    }
    assert_eq!(received, bytes);
    assert_eq!(pump.pending_bytes(), 0);
    assert_eq!(pump.accepted_input_bytes(), bytes.len());
    pump.close_input().unwrap();
}

#[test]
fn queue_backpressure_does_not_spend_cumulative_quota() {
    let (mut pump, _peer) = fixture(TransportLimits {
        pending_bytes: REPLY.len(),
        pending_frames: 1,
        total_input_bytes: REPLY.len() * 2,
        ..TransportLimits::default()
    });
    pump.enqueue(REPLY.to_vec()).unwrap();
    assert_eq!(pump.enqueue(REPLY.to_vec()), Err(TransportError::QueueFull));
    assert_eq!(pump.accepted_input_bytes(), REPLY.len());
    pump.pump().unwrap();
    pump.enqueue(REPLY.to_vec()).unwrap();
    pump.pump().unwrap();
    assert_eq!(pump.accepted_input_bytes(), REPLY.len() * 2);
    assert_eq!(
        pump.enqueue(REPLY.to_vec()),
        Err(TransportError::InputLimit)
    );
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn silent_peer_times_out_on_real_monotonic_clock() {
    let start = Instant::now();
    let (mut pump, _peer) = fixture(TransportLimits {
        wall_time: Duration::from_millis(60),
        ..TransportLimits::default()
    });
    let mut outcome = None;
    for _ in 0..20 {
        if let Err(e) = pump.pump() {
            outcome = Some(e);
            break;
        }
    }
    assert_eq!(outcome, Some(TransportError::DeadlineExceeded));
    assert!(start.elapsed() >= Duration::from_millis(60));
    assert!(start.elapsed() < Duration::from_secs(3));
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn stderr_overflow_suppresses_other_frames_from_same_batch() {
    let (mut pump, mut peer) = fixture(TransportLimits {
        stderr_bytes: 3,
        ..TransportLimits::default()
    });
    peer.output.write_all(REPLY).unwrap();
    peer.errors.write_all(b"abcd").unwrap();
    assert!(matches!(pump.pump(), Err(TransportError::StderrLimit)));
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

// Use bounded pipe writes and explicit pump progress instead of a producer
// thread: every chunk must be accounted for before the next is submitted.
fn fill_stderr_budget(pump: &mut StdioTransport, peer: &mut Peer) {
    const CHUNK_BYTES: usize = 1024;
    let mut expected = 0;
    while expected < MAX_STDERR_BYTES {
        let byte = if expected < 4096 { b'a' } else { b'b' };
        peer.errors.write_all(&[byte; CHUNK_BYTES]).unwrap();
        expected += CHUNK_BYTES;
        while pump.stderr_bytes() < expected {
            assert!(pump.pump().unwrap().frames.is_empty());
        }
        assert_eq!(pump.stderr_bytes(), expected);
    }
}

#[test]
fn accepts_exact_one_mib_cumulative_stderr_budget_and_eof() {
    let (mut pump, mut peer) = fixture(TransportLimits {
        stderr_bytes: MAX_STDERR_BYTES,
        ..TransportLimits::default()
    });
    fill_stderr_budget(&mut pump, &mut peer);
    #[cfg(feature = "trusted-app-server-probe")]
    assert_eq!(
        pump.trusted_probe_stderr(),
        &[b'a'; TRUSTED_PROBE_STDERR_CAPTURE_BYTES]
    );
    drop(peer.errors);
    assert!(pump.pump().unwrap().stderr_eof);
    assert_eq!(pump.stderr_bytes(), MAX_STDERR_BYTES);
}

#[test]
fn rejects_one_mib_plus_one_stderr_and_suppresses_same_batch_stdout() {
    let (mut pump, mut peer) = fixture(TransportLimits {
        stderr_bytes: MAX_STDERR_BYTES,
        ..TransportLimits::default()
    });
    fill_stderr_budget(&mut pump, &mut peer);
    peer.output.write_all(REPLY).unwrap();
    peer.errors.write_all(b"x").unwrap();
    assert!(matches!(pump.pump(), Err(TransportError::StderrLimit)));
    assert_eq!(pump.stderr_bytes(), MAX_STDERR_BYTES);
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn cumulative_stdout_limit_poisoned_across_polls() {
    let (mut pump, mut peer) = fixture(TransportLimits {
        decode: DecodeLimits {
            frame_bytes: REPLY.len(),
            stream_bytes: REPLY.len(),
            frames: 2,
        },
        ..TransportLimits::default()
    });
    peer.output.write_all(REPLY).unwrap();
    assert_eq!(pump.pump().unwrap().frames.len(), 1);
    peer.output.write_all(REPLY).unwrap();
    assert!(matches!(
        pump.pump(),
        Err(TransportError::Protocol(ProtocolError::StreamTooLarge))
    ));
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn accepts_exact_eight_mib_cumulative_stdout_budget() {
    let (mut pump, peer) = fixture(eight_mib_stdout_limits());
    let writer = nonblocking_writer(peer.output, large_reply_stream(MAX_STDOUT_BYTES));
    let mut frames = 0;
    while pump.stdout_bytes() < MAX_STDOUT_BYTES {
        frames += pump.pump().unwrap().frames.len();
    }
    writer.join().unwrap().unwrap();
    assert_eq!(pump.stdout_bytes(), MAX_STDOUT_BYTES);
    assert_eq!(frames, LARGE_REPLY_FRAMES);
}

#[test]
fn rejects_eight_mib_plus_one_cumulative_stdout_before_decoder() {
    let (mut pump, peer) = fixture(eight_mib_stdout_limits());
    let writer = nonblocking_writer(peer.output, large_reply_stream(MAX_STDOUT_BYTES + 1));
    let mut frames = 0;
    let error = loop {
        match pump.pump() {
            Ok(batch) => frames += batch.frames.len(),
            Err(error) => break error,
        }
    };
    writer.join().unwrap().unwrap();
    assert_eq!(error, TransportError::StdoutLimit);
    assert!(pump.stdout_bytes() <= MAX_STDOUT_BYTES);
    assert!(frames < LARGE_REPLY_FRAMES);
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn truncated_eof_and_broken_stdin_fail_closed() {
    let (mut pump, mut peer) = fixture(TransportLimits::default());
    peer.output.write_all(b"{").unwrap();
    drop(peer.output);
    assert!(pump.pump().unwrap().frames.is_empty());
    assert!(matches!(
        pump.pump(),
        Err(TransportError::Protocol(ProtocolError::TruncatedFrame))
    ));
    let (mut pump, peer) = fixture(TransportLimits::default());
    drop(peer.input);
    pump.enqueue(REPLY.to_vec()).unwrap();
    assert!(matches!(pump.pump(), Err(TransportError::InputClosed)));
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn rejects_invalid_descriptor_direction_and_nonpipe() {
    let (read, write) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let (errors, _peer) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    assert!(matches!(
        StdioTransport::new(read, write, errors, TransportLimits::default()),
        Err(TransportError::InvalidPipe)
    ));
    let (stdout, _out) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let (stderr, _err) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let file: OwnedFd = File::open("/dev/null").unwrap().into();
    assert!(matches!(
        StdioTransport::new(file, stdout, stderr, TransportLimits::default()),
        Err(TransportError::InvalidPipe)
    ));
}

#[test]
fn invalid_limits_and_bad_frame_leave_no_unbounded_write_path() {
    let (mut pump, _peer) = fixture(TransportLimits::default());
    for invalid in [b"".as_slice(), b"x", b"\n", b"a\nb\n"] {
        assert_eq!(
            pump.enqueue(invalid.to_vec()),
            Err(TransportError::InvalidFrame)
        );
    }
    assert_eq!(pump.accepted_input_bytes(), 0);
    pump.close_input().unwrap();
    assert_eq!(
        pump.enqueue(REPLY.to_vec()),
        Err(TransportError::InputClosed)
    );
    for stdout_bytes in [0, MAX_STDOUT_BYTES + 1] {
        let (_input, stdin) = pipe_with(PipeFlags::CLOEXEC).unwrap();
        let (stdout, _output) = pipe_with(PipeFlags::CLOEXEC).unwrap();
        let (stderr, _errors) = pipe_with(PipeFlags::CLOEXEC).unwrap();
        assert!(matches!(
            StdioTransport::new(
                stdin,
                stdout,
                stderr,
                TransportLimits {
                    stdout_bytes,
                    ..TransportLimits::default()
                }
            ),
            Err(TransportError::InvalidLimits)
        ));
    }
    let (stdout, _out) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let (stderr, _err) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let (_in, stdin) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    assert!(matches!(
        StdioTransport::new(
            stdin,
            stdout,
            stderr,
            TransportLimits {
                wall_time: Duration::ZERO,
                ..TransportLimits::default()
            }
        ),
        Err(TransportError::InvalidLimits)
    ));
}

#[test]
fn output_eof_with_pending_input_never_sends_the_queued_request() {
    let (mut pump, mut peer) = fixture(TransportLimits::default());
    drop(peer.output);
    pump.enqueue(REPLY.to_vec()).unwrap();
    assert!(matches!(
        pump.pump(),
        Err(TransportError::UnexpectedOutputEof)
    ));
    let mut byte = [0];
    assert_eq!(peer.input.read(&mut byte).unwrap(), 0);
    assert!(matches!(pump.pump(), Err(TransportError::Closed)));
}

#[test]
fn rejects_reused_pipe_identity() {
    let (input, stdin) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    let same = rustix::io::dup(&input).unwrap();
    let (stderr, _stderr_writer) = pipe_with(PipeFlags::CLOEXEC).unwrap();
    assert!(matches!(
        StdioTransport::new(stdin, same, stderr, TransportLimits::default()),
        Err(TransportError::InvalidPipe)
    ));
}

#[test]
fn active_output_does_not_renew_the_absolute_deadline() {
    let start = Instant::now();
    let (mut pump, mut peer) = fixture(TransportLimits {
        wall_time: Duration::from_millis(80),
        ..TransportLimits::default()
    });
    let mut observed = None;
    for _ in 0..100 {
        peer.output.write_all(REPLY).unwrap();
        match pump.pump() {
            Ok(batch) => assert_eq!(batch.frames.len(), 1),
            Err(error) => {
                observed = Some(error);
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(observed, Some(TransportError::DeadlineExceeded));
    assert!(start.elapsed() >= Duration::from_millis(80));
    assert!(start.elapsed() < Duration::from_secs(3));
}
