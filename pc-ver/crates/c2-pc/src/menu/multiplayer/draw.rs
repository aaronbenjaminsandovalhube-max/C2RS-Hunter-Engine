//! Drawing for the multiplayer join, host and lobby tabs, and their button and field widgets.

use super::*;

impl Menu {
    pub(super) fn draw_mp_join(&self, out: &mut Vec<Sprite>) {
        use super::super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            60.0,
            130.0,
            14.0,
            if dhc { palette::HI() } else { SAND },
            "LAN SESSIONS",
        );
        self.mp_button(out, MP_REFRESH_RECT, "REFRESH", false);
        for (i, entry) in self.mp.discovered.iter().take(6).enumerate() {
            let r = (60.0, 160.0 + i as f32 * 34.0, 680.0, 30.0);
            let selected = self.mp.selected_lan == Some(i) || inside(self.cursor, r);
            if dhc {
                self.term_box(
                    out,
                    r,
                    if selected {
                        palette::MD()
                    } else {
                        palette::BG()
                    },
                    if selected {
                        palette::HI()
                    } else {
                        palette::LINE()
                    },
                );
            } else {
                self.fill(
                    out,
                    r,
                    if selected {
                        [0.20, 0.30, 0.20, 0.9]
                    } else {
                        [0.05, 0.08, 0.05, 0.8]
                    },
                );
            }
            let label = match &entry.info {
                Some(info) => format!(
                    "{}  |  {}  |  {}/{}  |  {}",
                    info.session_name, info.map_id, info.players, info.max_players, info.game_id
                ),
                None => format!("Incompatible host (protocol {})", entry.protocol),
            };
            let text_col = if dhc {
                if selected {
                    palette::INV()
                } else {
                    palette::HI()
                }
            } else {
                SAND
            };
            self.text(out, r.0 + 10.0, r.1 + 8.0, 14.0, text_col, &label);
        }
        if self.mp.discovered.is_empty() {
            self.text(
                out,
                64.0,
                176.0,
                14.0,
                if dhc { palette::LO() } else { DIM },
                "No LAN hosts found yet.",
            );
        }
        self.mp_field(
            out,
            MP_ADDR_RECT,
            "ADDRESS",
            &self.mp.join_addr,
            self.mp.field == Some(MpField::JoinAddr),
        );
        self.mp_field(
            out,
            MP_PASS_RECT,
            "PASSWORD",
            &self.mp.password,
            self.mp.field == Some(MpField::Password),
        );
        self.mp_button(out, MP_JOIN_BTN, "JOIN HUNT", false);
        self.mp_button(out, MP_OBSERVE_BTN, "OBSERVE", false);
    }

    pub(super) fn draw_mp_host(&self, out: &mut Vec<Sprite>) {
        self.mp_field(
            out,
            MP_SESSION_RECT,
            "SESSION NAME",
            &self.mp.session_name,
            self.mp.field == Some(MpField::SessionName),
        );
        self.mp_field(
            out,
            MP_PORT_RECT,
            "UDP PORT",
            &self.mp.port_text,
            self.mp.field == Some(MpField::Port),
        );
        self.mp_field(
            out,
            MP_PASS_RECT,
            "PASSWORD",
            &self.mp.password,
            self.mp.field == Some(MpField::Password),
        );
        self.mp_button(out, MP_START_HOST_BTN, "START HOST", false);
    }

    pub(super) fn draw_mp_lobby(&self, out: &mut Vec<Sprite>) {
        use super::super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            60.0,
            124.0,
            16.0,
            if dhc { palette::HI() } else { SAND },
            "SESSION LOBBY",
        );

        let roster = self.lobby_roster();
        if dhc {
            self.term_box(out, MP_ROSTER_RECT, palette::BG(), palette::LINE());
        } else {
            self.fill(out, MP_ROSTER_RECT, [0.04, 0.06, 0.04, 0.85]);
        }
        let header_col = if dhc { palette::MD() } else { HOVER };
        self.text(
            out,
            MP_ROSTER_RECT.0 + 10.0,
            MP_ROSTER_RECT.1 + 10.0,
            12.0,
            header_col,
            &format!("HUNTERS ({})", roster.len()),
        );
        let max_scroll = roster.len().saturating_sub(MP_ROSTER_VISIBLE_ROWS);
        if max_scroll > 0 {
            let up_col = if self.mp.roster_scroll > 0 {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::LO()
            } else {
                [0.35, 0.38, 0.34, 0.7]
            };
            let dn_col = if self.mp.roster_scroll < max_scroll {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::LO()
            } else {
                [0.35, 0.38, 0.34, 0.7]
            };
            self.text(
                out,
                MP_ROSTER_UP_BTN.0 + 4.0,
                MP_ROSTER_UP_BTN.1 + 4.0,
                12.0,
                up_col,
                "^",
            );
            self.text(
                out,
                MP_ROSTER_DOWN_BTN.0 + 4.0,
                MP_ROSTER_DOWN_BTN.1 + 4.0,
                12.0,
                dn_col,
                "v",
            );
        }
        let sep_rect = (
            MP_ROSTER_RECT.0 + 8.0,
            MP_ROSTER_RECT.1 + 28.0,
            MP_ROSTER_RECT.2 - 16.0,
            1.0,
        );
        self.fill(
            out,
            sep_rect,
            if dhc {
                palette::LINE()
            } else {
                [0.22, 0.28, 0.20, 0.7]
            },
        );

        let first = self.mp.roster_scroll.min(max_scroll);
        for (i, (name, is_ready)) in roster
            .iter()
            .skip(first)
            .take(MP_ROSTER_VISIBLE_ROWS)
            .enumerate()
        {
            let y = MP_ROSTER_RECT.1 + 36.0 + i as f32 * MP_ROSTER_ROW_H;
            let badge = if *is_ready { "[READY]" } else { "[...]" };
            let badge_w = self.text_width(12.0, badge);
            let badge_x = MP_ROSTER_RECT.0 + MP_ROSTER_RECT.2 - 14.0 - badge_w;
            let badge_col = if *is_ready {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::MD()
            } else {
                SAND
            };
            let name_col = if dhc { palette::HI() } else { SAND };
            let max_name_w = (badge_x - (MP_ROSTER_RECT.0 + 10.0) - 6.0).max(20.0);
            let mut shown_name = name.clone();
            while !shown_name.is_empty() && self.text_width(12.0, &shown_name) > max_name_w {
                shown_name.pop();
            }
            self.text(out, MP_ROSTER_RECT.0 + 10.0, y, 12.0, name_col, &shown_name);
            self.text(out, badge_x, y, 12.0, badge_col, badge);
        }

        if max_scroll > 0 {
            let track_x = MP_ROSTER_RECT.0 + MP_ROSTER_RECT.2 - 6.0;
            let track_y = MP_ROSTER_RECT.1 + 34.0;
            let track_h = MP_ROSTER_RECT.3 - 42.0;
            let total = roster.len().max(1) as f32;
            let thumb_h = (track_h * (MP_ROSTER_VISIBLE_ROWS as f32 / total)).clamp(18.0, track_h);
            let thumb_y = track_y + (track_h - thumb_h) * (first as f32 / max_scroll as f32);
            self.fill(
                out,
                (track_x, track_y, 3.0, track_h),
                if dhc {
                    palette::LINE()
                } else {
                    [0.12, 0.16, 0.12, 0.7]
                },
            );
            self.fill(
                out,
                (track_x, thumb_y, 3.0, thumb_h),
                if dhc { palette::HI() } else { HOVER },
            );
        }

        let chat_box = (284.0, 152.0, 456.0, 260.0);
        if dhc {
            self.term_box(out, chat_box, palette::BG(), palette::LINE());
        } else {
            self.fill(out, chat_box, [0.04, 0.06, 0.04, 0.85]);
        }
        let start = self.mp.chat_log.len().saturating_sub(12);
        let chat_col = if dhc { palette::HI() } else { SAND };
        for (i, line) in self.mp.chat_log[start..].iter().enumerate() {
            self.text(out, 296.0, 164.0 + i as f32 * 20.0, 13.0, chat_col, line);
        }
        self.mp_field(
            out,
            MP_CHAT_INPUT_RECT,
            "CHAT",
            &self.mp.chat_input,
            self.mp.field == Some(MpField::Chat),
        );
        let action_label = match &self.mp.session {
            Some(LobbySession::Host(_)) => "START HUNT",
            Some(LobbySession::Hunter(_)) => {
                if self.mp.ready {
                    "READY (ON)"
                } else {
                    "READY"
                }
            }
            _ => "WAITING",
        };
        self.mp_button(out, MP_ACTION_BTN, action_label, self.mp.ready);
        self.mp_button(out, MP_LEAVE_BTN, "LEAVE", false);
    }

    pub(super) fn mp_button(&self, out: &mut Vec<Sprite>, r: Rect, label: &str, active: bool) {
        use super::super::terminal::palette;
        let hovered = inside(self.cursor, r);
        let col = if self.terminal_style() {
            let (bg, line, col) = if active {
                (palette::MD(), palette::HI(), palette::INV())
            } else if hovered {
                (palette::LINE(), palette::HI(), palette::HI())
            } else {
                (palette::BG(), palette::LINE(), palette::MD())
            };
            self.term_box(out, r, bg, line);
            col
        } else {
            let bg = if active {
                [0.22, 0.36, 0.22, 0.95]
            } else if hovered {
                [0.18, 0.25, 0.18, 0.95]
            } else {
                [0.08, 0.11, 0.08, 0.9]
            };
            self.fill(out, r, bg);
            if hovered || active {
                HOVER
            } else {
                SAND
            }
        };
        let x = r.0 + (r.2 - self.text_width(14.0, label)) / 2.0;
        self.text(out, x, r.1 + 9.0, 14.0, col, label);
    }

    pub(super) fn mp_field(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        label: &str,
        value: &str,
        focused: bool,
    ) {
        use super::super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            r.0,
            r.1 - 18.0,
            12.0,
            if dhc { palette::LO() } else { DIM },
            label,
        );
        if dhc {
            self.term_box(
                out,
                r,
                if focused {
                    palette::LINE()
                } else {
                    palette::BG()
                },
                if focused {
                    palette::HI()
                } else {
                    palette::LINE()
                },
            );
        } else {
            self.fill(
                out,
                r,
                if focused {
                    [0.16, 0.22, 0.16, 0.95]
                } else {
                    [0.04, 0.06, 0.04, 0.9]
                },
            );
        }
        let shown = if focused {
            format!("{value}_")
        } else {
            value.to_owned()
        };
        let text_col = if dhc {
            if focused {
                palette::HI()
            } else {
                palette::MD()
            }
        } else if focused {
            HOVER
        } else {
            SAND
        };
        self.text(out, r.0 + 8.0, r.1 + 9.0, 14.0, text_col, &shown);
    }
}
