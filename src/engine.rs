use std::sync::mpsc::{ self, Receiver, Sender };

use cpal::traits::{ DeviceTrait, HostTrait, StreamTrait };
use crate::{ processors::NoteEvent, track::Track };

enum EngineCommand {
    Note { track_id: u32, event: NoteEvent },
    Param { track_id: u32, id: u32, value: f32 },
    TrackGain { track_id: u32, gain: f32 },
    AddTrack(Box<Track>),
    RemoveTrack(u32),
}

pub struct AudioEngine {
    _stream: cpal::Stream,
    cmd_tx: Sender<EngineCommand>,
    garbage_rx: Receiver<Track>,

    sample_rate: f32,
}

impl AudioEngine {
    pub fn new(block_size: usize, num_tracks: usize) -> Self {
        let host = cpal::default_host();
        let device = host.default_output_device().expect("no output device");
        let config = device.default_output_config().expect("no default config");
        let sample_rate = config.sample_rate().0 as f32;
        let channels = config.channels() as usize;
        println!("{:?}", channels);

        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCommand>();
        let (garbage_tx, garbage_rx) = mpsc::channel::<Track>();

        let mut process_thread = AudioTread::new(garbage_tx, block_size, num_tracks);

        let stream = device
            .build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| {
                    process_thread.process_loop(data, channels, &cmd_rx);
                },
                |err| eprintln!("stream error: {err}"),
                None,
            )
            .expect("failed to build output stream");

        stream.play().expect("failed to start stream");
        Self { _stream: stream, cmd_tx, garbage_rx, sample_rate }
    }

    fn send(&self, cmd: EngineCommand) { let _ = self.cmd_tx.send(cmd); }

    pub fn add_track(&self, track: Box<Track>) {
        self.send(EngineCommand::AddTrack(track));
    }

    pub fn remove_track(&self, track_id: u32) {
        self.send(EngineCommand::RemoveTrack(track_id));
    }

    pub fn note_on(&self, track_id: u32, note: u8) {
        self.send(EngineCommand::Note {
            track_id, event: NoteEvent::NoteOn { note }
        });
    }

    pub fn note_off(&self, track_id: u32, note: u8) {
        self.send(EngineCommand::Note {
            track_id, event: NoteEvent::NoteOff { note }
        });
    }

    pub fn set_param(&self, track_id: u32, id: u32, value: f32) {
        self.send(EngineCommand::Param { track_id, id, value });
    }

    pub fn set_track_gain(&self, track_id: u32, gain: f32) {
        self.send(EngineCommand::TrackGain { track_id, gain });
    }

    pub fn collect_garbage(&self) {
        while let Ok(track) = self.garbage_rx.try_recv() { drop(track); }
    }

    pub fn get_sample_rate(&self) -> f32 { self.sample_rate }
}

// Lives on the autio thread
struct AudioTread {
    tracks: Vec<Track>,
    garbage_tx: Sender<Track>,
    block_size: usize,

    l_data: Vec<f32>,
    r_data: Vec<f32>,
}

impl AudioTread {
    pub fn new(garbage_tx: Sender<Track>, block_size: usize, num_tracks: usize) -> Self {
        Self {
            tracks: Vec::with_capacity(num_tracks),
            garbage_tx,
            block_size,

            l_data: vec![0.0f32; block_size],
            r_data: vec![0.0f32; block_size],
        }
    }
    
    pub fn process_loop(
        &mut self,
        data: &mut [f32],
        channels: usize,
        cmd_rx: &Receiver<EngineCommand>,
    ) {
        while let Ok(cmd) = cmd_rx.try_recv() {
            self.handle_event(cmd);
        }

        for chunk in data.chunks_mut(self.block_size * channels) {
            let frames = chunk.len() / channels;
            self.process_tracks();

            let (l, r) = (&mut self.l_data[..frames], &mut self.r_data[..frames]);

            for (i, frame) in chunk.chunks_mut(channels).enumerate() {
                match channels {
                    1 => frame[0] = 0.5 * (l[i] + r[i]),
                    _ => {
                        frame[0] = l[i].clamp(-1.0, 1.0);
                        frame[1] = r[i].clamp(-1.0, 1.0);
                        for extra in &mut frame[2..] { *extra = 0.0; }
                    },
                }
            }
        }
    }

    fn process_tracks(&mut self) {
        self.l_data.fill(0.0);
        self.r_data.fill(0.0);

        let n = self.l_data.len();

        for track in self.tracks.iter_mut() {
            let buf = &mut track.buffer[..n];
            track.instrument.process(buf);
            // for fx in &mut t.effects { fx.process(buf); }

            // Linear pan law
            let pan = track.pan * 0.5 + 0.5; // From -1 to 1 -> 0 to 1
            let (gain_l, gain_r) = (pan, 1. - pan);

            for i in 0..n {
                self.l_data[i] += buf[i] * gain_l;
                self.r_data[i] += buf[i] * gain_r;
            }
        }
    }

    pub fn handle_event(&mut self, cmd: EngineCommand) -> Option<u32> {
        match cmd {
            EngineCommand::Note { track_id, event } => {
                self.tracks[track_id as usize].handle_event(event);
            },

            EngineCommand::AddTrack(t) => {
                self.tracks.push(*t);
                return Some(self.tracks.len() as u32);
            },
            EngineCommand::RemoveTrack(id) => {
                let t = self.tracks.swap_remove(id as usize);
                let _ = self.garbage_tx.send(t);
            }
            EngineCommand::TrackGain { track_id, gain } => {},

            EngineCommand::Param { track_id, id, value } => {
                self.tracks[track_id as usize].set_param(id, value);
            },
        };
        
        None
    }
}
