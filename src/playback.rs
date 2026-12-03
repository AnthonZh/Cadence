use super::*;

const FRAME_INTERVAL: Duration = Duration::from_millis(16);

impl DrillApp {
    pub(super) fn toggle_play(&mut self, ctx: &egui::Context) {
        if self.playing {
            self.stop_playback();
            return;
        }
        if self.playhead >= self.show.total_counts() as f32 {
            self.playhead = 0.0;
            self.follow_playhead();
        }
        self.playing = true;
        self.start_audio();
        self.last_frame = Instant::now();
        ctx.request_repaint();
    }

    /// Moves the playhead by the time that passed since the last frame.
    pub(super) fn advance_playback(&mut self, ctx: &egui::Context) {
        let seconds = self.last_frame.elapsed().as_secs_f32();
        let end = self.show.total_counts() as f32;
        self.last_frame = Instant::now();
        self.playhead = (self.playhead + seconds * self.show.music.bpm / 60.0).min(end);
        self.follow_playhead();
        if self.playhead >= end {
            self.stop_playback();
        } else {
            ctx.request_repaint_after(FRAME_INTERVAL);
        }
    }

    pub(super) fn stop_playback(&mut self) {
        self.playing = false;
        self.stop_audio();
    }

    fn start_audio(&mut self) {
        self.stop_audio();
        let Some(path) = self.show.music.path.as_deref() else {
            return;
        };
        let seek =
            self.show.music.offset_seconds + self.playhead * 60.0 / self.show.music.bpm.max(1.0);
        match platform::start_audio(Path::new(path), seek) {
            Ok(process) => self.audio_process = Some(process),
            Err(error) => self.status = format!("Music playback failed: {error}"),
        }
    }

    pub(super) fn stop_audio(&mut self) {
        if let Some(mut process) = self.audio_process.take() {
            let _ = process.kill();
            let _ = process.wait();
        }
    }
}
