//! Shared visual elements. Icons are rasterized once per egui context.
use super::*;

#[derive(Clone, Copy, Hash)]
pub(super) enum Icon {
    Home,
    Edit,
    Scenes,
    Film,
    Export,
    Guide,
    Settings,
    Voice,
    Palette,
    Folder,
    Plus,
    Play,
    Arrow,
    Lock,
    Chart,
    Chat,
}

impl Icon {
    pub(super) fn image(self, ui: &egui::Ui, size: f32, color: Color32) -> egui::Image<'static> {
        let id = egui::Id::new(("studio-icon", self));
        let tex = ui.ctx().data_mut(|data| data.get_temp::<TextureHandle>(id));
        let tex = tex.unwrap_or_else(|| {
            let path = match self {
                Self::Home => "M3 10 12 3 21 10V20Q21 21 20 21H15V14H9V21H4Q3 21 3 20Z",
                Self::Edit => "M4 16 16.8 3.2Q18 2 19.2 3.2L20.8 4.8Q22 6 20.8 7.2L8 20 3 21Z M14.5 5.5 18.5 9.5 M13 21H21",
                Self::Scenes => "M3 5H21V19H3Z M9 5V19 M15 5V19",
                Self::Film => "M3 9H21V19Q21 21 19 21H5Q3 21 3 19Z M3 9 2 5 19 2 20 6Z M7 4 10 8 M13 3 16 7",
                Self::Export => "M12 3V15 M7 10 12 15 17 10 M3 15V19Q3 21 5 21H19Q21 21 21 19V15",
                Self::Guide => "M12 6Q8 3 2 5V20Q8 18 12 21 16 18 22 20V5Q16 3 12 6V21",
                Self::Settings => "M3 6H7 M11 6H21 M3 18H13 M17 18H21 M7 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0 M13 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
                Self::Voice => "M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0Z M5 10v1a7 7 0 0 0 14 0v-1 M12 18v4 M9 22h6",
                Self::Palette => "M12 2C6 2 2 6 2 12S6 22 12 22C15 22 15 20 14 18Q12 15 16 15H18C24 15 23 2 12 2Z M6 12h.5 M9 7.5h.5 M14 6.5h.5 M18 10h.5",
                Self::Folder => "M3 5Q3 4 4 4H9L12 7H20Q21 7 21 8V19Q21 20 20 20H4Q3 20 3 19Z M3 10H21",
                Self::Plus => "M5 12H19 M12 5V19",
                Self::Play => "M6 4Q6 3 7 3.5L20 11.5Q21 12 20 12.5L7 20.5Q6 21 6 20Z",
                Self::Arrow => "M4 12H20 M14 6 20 12 14 18",
                Self::Lock => "M5 10H19V21H5Z M8 10V7a4 4 0 1 1 8 0v3",
                Self::Chart => "M3 3V21H21 M7 15 11 10 14 13 20 6",
                Self::Chat => "M4 5H20V16H10L5 20V16H4Z M8 9.5H16 M8 12.5H13",
            };
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="{path}" fill="none" stroke="white" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/></svg>"#);
            let (w,h,rgba) = rgba_icon(&svg, 64);
            let tex = texture(ui.ctx(), "icon", w,h,&rgba);
            ui.ctx().data_mut(|data| data.insert_temp(id, tex.clone()));
            tex
        });
        egui::Image::new((tex.id(), Vec2::splat(size))).tint(color)
    }

    pub(super) fn paint(self, ui: &egui::Ui, center: egui::Pos2, size: f32, color: Color32) {
        self.image(ui, size, color)
            .paint_at(ui, egui::Rect::from_center_size(center, Vec2::splat(size)));
    }
}

pub(super) fn tool_title(ui: &mut egui::Ui, icon: Icon, label: &str, tint: Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, 10.0, tint.gamma_multiply(0.14));
        icon.paint(ui, rect.center(), 20.0, tint);
        title(ui, label, 19.0);
    });
}

/// A compact, keyboard-accessible tab bar shared by the guide and settings.
pub(super) fn tabs<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    selected: &mut T,
    choices: &[(T, &str)],
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for &(value, label) in choices {
            let active = *selected == value;
            let response = ui.selectable_label(
                active,
                RichText::new(label)
                    .color(if active { super::light_blue() } else { TEXT2 })
                    .strong(),
            );
            if response.clicked() {
                *selected = value;
            }
        }
    });
    ui.add_space(10.0);
}

pub(super) const MINT: Color32 = Color32::from_rgb(0x0E, 0x93, 0x84);
pub(super) const VIOLET: Color32 = Color32::from_rgb(0x6E, 0x4F, 0xE0);
