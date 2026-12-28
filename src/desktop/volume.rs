use super::*;

impl App {
    pub(super) fn volume_input(&mut self) {
        if self.client.is_none() || self.keys.overlay_open() || self.controls.chat.is_some() {
            return;
        }
        let step =
            i16::from(self.keys.hit(Action::Louder)) - i16::from(self.keys.hit(Action::Quieter));
        let mute = self.keys.hit(Action::Mute);
        if mute {
            self.muted = !self.muted;
        }
        if step != 0 || mute {
            self.levels.master = (i16::from(self.levels.master) + 5 * step).clamp(0, 100) as u8;
            let tr = language(self.locale);
            let label = if self.muted {
                tr("Muted", "Звук выключен")
            } else {
                tr("Volume", "Громкость")
            };
            self.notice = Some((format!("{label}   {}%", self.levels.master), Instant::now()));
        }
    }
}
