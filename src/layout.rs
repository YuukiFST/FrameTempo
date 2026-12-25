//! Onde fica cada parte da janela, em DIPs. Tudo se apoia em três linhas verticais: a borda dos painéis, o texto
//! dentro deles e a coluna dos controles.

use crate::paint::{Font, Rect, Theme};

const SIDEBAR_WIDTH: f32 = 248.0;
const EDGE: f32 = 12.0;
const GAP: f32 = 8.0;
const PANEL_INSET: f32 = 16.0;
const LABEL_LANE: f32 = 104.0;
const BUTTON: f32 = 32.0;
const FIELD: f32 = 40.0;
const CAPTION: f32 = 18.0;
/// Entre a borda de um grupo de opções e as opções.
const GROUP_INSET: f32 = 3.0;
pub const SWITCH_WIDTH: f32 = 36.0;
/// Espaço para o anel de foco não encostar no rótulo nem na chave.
pub const SWITCH_MARGIN: f32 = 8.0;
const READOUT_COUNT: f32 = 4.0;
/// Mais alto que isto, o gráfico só ganha vazio.
const GRAPH_MAXIMUM_HEIGHT: f32 = 240.0;

/// O que muda o arranjo além do tamanho da janela.
pub struct Content<'a> {
    pub is_connected: bool,
    pub presets: &'a [String],
    pub modes: &'a [&'a str],
    pub has_fps_error: bool,
    pub has_timeline: bool,
    /// O rótulo do botão do aviso, vazio quando ele não tem botão; `None` sem aviso.
    pub notice: Option<&'a str>,
}

#[derive(Default)]
pub struct Layout {
    pub sidebar: Rect,
    pub filter: Rect,
    pub games: Rect,
    pub add: Rect,
    pub title: Rect,
    pub state: Rect,
    pub remove: Rect,
    pub settings: Rect,
    /// Vai do rótulo até a chave: clicar no nome também liga e desliga.
    pub toggle: Rect,
    pub fps: Rect,
    pub preset_group: Rect,
    pub presets: Vec<Rect>,
    pub fps_error: Rect,
    pub mode_label: Rect,
    pub mode_group: Rect,
    pub modes: Vec<Rect>,
    pub mode_text: Rect,
    pub live: Rect,
    pub readouts: Rect,
    pub timeline: Rect,
    pub graph_label: Rect,
    pub graph: Rect,
    pub notice: Rect,
    pub notice_action: Rect,
}

impl Layout {
    pub fn new(width: f32, height: f32, theme: &Theme, content: &Content) -> Self {
        let sidebar = Rect::new(0.0, 0.0, SIDEBAR_WIDTH, height);
        let filter = Rect::new(EDGE, EDGE, SIDEBAR_WIDTH - 2.0 * EDGE, BUTTON);
        let add = Rect::new(EDGE, height - EDGE - BUTTON, filter.w, BUTTON);
        let games = Rect::new(EDGE, filter.bottom() + GAP, filter.w, add.y - filter.bottom() - 2.0 * GAP);

        let left = SIDEBAR_WIDTH + PANEL_INSET;
        let wide = width - PANEL_INSET - left;
        let text = left + PANEL_INSET;
        let text_wide = wide - 2.0 * PANEL_INSET;
        let controls = text + LABEL_LANE;

        let remove_width = theme.text_width("Remove", Font::Body).ceil() + 24.0;
        let remove = Rect::new(left + wide - remove_width, EDGE, remove_width, BUTTON);
        let title = Rect::new(text, EDGE, remove.x - GAP - text, 28.0);
        let state = Rect::new(text, title.bottom(), title.w, CAPTION);

        let settings_top = state.bottom() + EDGE;
        let fps = Rect::new(controls + SWITCH_WIDTH + 16.0, settings_top + PANEL_INSET, 128.0, FIELD);
        let toggle = Rect::new(text - SWITCH_MARGIN, fps.y, LABEL_LANE + SWITCH_WIDTH + 2.0 * SWITCH_MARGIN, FIELD);
        let (preset_group, presets) = group(fps.right() + EDGE, fps.y + (FIELD - BUTTON) / 2.0, theme, content.presets.iter().map(String::as_str));
        let fps_error = Rect::new(fps.x, fps.bottom() + 4.0, text + text_wide - fps.x, CAPTION);

        let modes_top = if content.has_fps_error { fps_error.bottom() } else { fps.bottom() } + 12.0;
        let (mode_group, modes) = group(controls, modes_top, theme, content.modes.iter().copied());
        let mode_label = Rect::new(text, modes_top, LABEL_LANE, BUTTON);
        let mode_text = Rect::new(controls, mode_group.bottom() + 6.0, text_wide - LABEL_LANE, CAPTION);
        let settings = Rect::new(left, settings_top, wide, mode_text.bottom() + 14.0 - settings_top);

        let notice_height = if content.notice.is_some() { 48.0 } else { 0.0 };
        // Sem o RTSS, o aviso é a única coisa a ler e fica no começo.
        let notice_top = if content.is_connected { height - EDGE - notice_height } else { EDGE };
        let notice = Rect::new(left, notice_top, wide, notice_height);
        let action_width = content.notice.filter(|label| !label.is_empty()).map_or(0.0, |label| theme.text_width(label, Font::Body) + 24.0);
        let notice_action = Rect::new(notice.right() - GAP - action_width, notice.y + GAP, action_width, BUTTON);

        let live_top = settings.bottom() + EDGE;
        let live_bottom = if content.notice.is_some() { notice.y - EDGE } else { height - EDGE };
        let readouts = Rect::new(text, live_top + 14.0, text_wide, 50.0);
        let timeline = Rect::new(text, readouts.bottom() + PANEL_INSET, text_wide, 62.0);
        let graph_top = if content.has_timeline { timeline.bottom() } else { readouts.bottom() } + PANEL_INSET;
        let graph_label = Rect::new(text, graph_top, text_wide, CAPTION);
        let graph_y = graph_label.bottom() + 6.0;
        let graph = Rect::new(text, graph_y, text_wide, (live_bottom - PANEL_INSET - graph_y).clamp(0.0, GRAPH_MAXIMUM_HEIGHT));
        let live = Rect::new(left, live_top, wide, graph.bottom() + PANEL_INSET - live_top);

        Self {
            sidebar,
            filter,
            games,
            add,
            title,
            state,
            remove,
            settings,
            toggle,
            fps,
            preset_group,
            presets,
            fps_error,
            mode_label,
            mode_group,
            modes,
            mode_text,
            live,
            readouts,
            timeline,
            graph_label,
            graph,
            notice,
            notice_action,
        }
    }

    /// A primeira coluna começa na linha do texto; as outras, depois do traço que as separa.
    pub fn readout(&self, index: usize) -> Rect {
        let width = self.readouts.w / READOUT_COUNT;
        let indent = if index == 0 { 0.0 } else { PANEL_INSET };
        Rect::new(self.readouts.x + width * index as f32 + indent, self.readouts.y, width - indent, self.readouts.h)
    }
}

/// Opções lado a lado sobre um fundo comum, cada uma com a largura do próprio texto.
fn group<'a>(left: f32, top: f32, theme: &Theme, labels: impl Iterator<Item = &'a str>) -> (Rect, Vec<Rect>) {
    let mut x = left + GROUP_INSET;
    let options = labels
        .map(|label| {
            let area = Rect::new(x, top + GROUP_INSET, theme.text_width(label, Font::Body).ceil() + 24.0, BUTTON - 2.0 * GROUP_INSET);
            x = area.right();
            area
        })
        .collect();
    (Rect::new(left, top, x + GROUP_INSET - left, BUTTON), options)
}
