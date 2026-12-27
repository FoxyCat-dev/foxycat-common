//! FR-COMMON-021 integration spike: iced 0.14 + iced_exwlshell 0.21.4.
//!
//! Creates:
//! - a layer-shell top bar on every output (`StartMode::AllScreens`, Top layer,
//!   exclusive zone 32, keyboard interactivity None);
//! - an extra keyboard-interactive layer surface (Bottom anchored, Exclusive);
//! - a normal xdg-shell toplevel window requesting server-side decorations.
//!
//! Logs shell/output lifecycle events. Run under an existing Wayland compositor
//! with an external timeout (e.g. `timeout 6s cargo run`); no automatic exit is
//! built in so `SPIKE_HOLD=1`-style manual inspection works too.

use std::collections::HashMap;

use iced::window::Id;
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Subscription, Task, Theme};
use iced_exwlshell::actions::IcedXdgWindowSettings;
use iced_exwlshell::daemon;
use iced_exwlshell::reexport::{
    Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings, OutputOption,
};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_exwlshell::to_exwlshell_message;
use iced_wayland_subscriber::shell::{ShellEvent, ShellInfo, ShellReceiver, ShellType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceKind {
    ExtraLayer,
    NormalWindow,
}

#[to_exwlshell_message]
#[derive(Debug, Clone)]
enum Message {
    Increment,
    OpenWindow,
    OpenExtraLayer,
    Close(Id),
    CloseRequested(Id),
    WindowClosed(Id),
    Shell(ShellEvent),
    TextChanged(String),
}

struct Spike {
    shell_events: ShellReceiver,
    windows: HashMap<Id, SurfaceKind>,
    outputs_seen: usize,
    count: i64,
    text: String,
}

impl Spike {
    fn new(shell_events: ShellReceiver) -> Self {
        Self {
            shell_events,
            windows: HashMap::new(),
            outputs_seen: 0,
            count: 0,
            text: String::new(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Increment => {
                self.count += 1;
                Task::none()
            }
            Message::OpenWindow => self.open_normal_window(),
            Message::OpenExtraLayer => self.open_extra_layer(),
            Message::Close(id) => {
                eprintln!("[spike] closing window {id:?}");
                iced::window::close(id)
            }
            Message::CloseRequested(id) => {
                eprintln!("[spike] compositor requested close for {id:?}");
                iced::window::close(id)
            }
            Message::WindowClosed(id) => {
                eprintln!("[spike] window closed event {id:?}");
                self.windows.remove(&id);
                Task::none()
            }
            Message::Shell(event) => {
                match &event {
                    ShellEvent::OutputAdded(output) => {
                        self.outputs_seen += 1;
                        eprintln!(
                            "[spike] output added: global_id={} name={:?} logical_size={:?} scale_factor={}",
                            output.id, output.name, output.logical_size, output.scale_factor
                        );
                    }
                    ShellEvent::OutputUpdated(output) => {
                        eprintln!(
                            "[spike] output updated: global_id={} name={:?} logical_size={:?}",
                            output.id, output.name, output.logical_size
                        );
                    }
                    ShellEvent::OutputRemoved(output) => {
                        eprintln!(
                            "[spike] output removed: global_id={} name={:?}",
                            output.id, output.name
                        );
                    }
                    ShellEvent::NewShell(info) => {
                        eprintln!(
                            "[spike] shell surface created: kind={:?} window={:?}",
                            info.shell, info.window
                        );
                    }
                    ShellEvent::Closed(id) => {
                        eprintln!("[spike] shell closed: window={id:?}");
                    }
                    ShellEvent::Locked => eprintln!("[spike] session locked"),
                    ShellEvent::LockDenied => eprintln!("[spike] session lock denied by compositor"),
                    ShellEvent::LockedFinished => eprintln!("[spike] session lock finished"),
                    other => eprintln!("[spike] shell event: {other:?}"),
                }
                Task::none()
            }
            Message::TextChanged(value) => {
                eprintln!("[spike] text input changed: {value:?}");
                self.text = value;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn open_normal_window(&mut self) -> Task<Message> {
        let (id, task) = Message::base_window_open(IcedXdgWindowSettings {
            app_id: Some("foxycat-spike".to_owned()),
            client_side_decorations: false,
            ..Default::default()
        });
        eprintln!("[spike] opening normal xdg window {id:?}");
        self.windows.insert(id, SurfaceKind::NormalWindow);
        task
    }

    fn open_extra_layer(&mut self) -> Task<Message> {
        let (id, task) = Message::layershell_open(NewLayerShellSettings {
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            exclusive_zone: Some(36),
            size: LayerSize::fill_width(36),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::LastOutput,
            ..Default::default()
        });
        eprintln!("[spike] opening extra layer surface {id:?}");
        self.windows.insert(id, SurfaceKind::ExtraLayer);
        task
    }

    fn view(&self, id: Id) -> Element<'_, Message> {
        match self.windows.get(&id) {
            Some(SurfaceKind::ExtraLayer) => container(
                row![
                    text("Keyboard-interactive layer (Exclusive):").size(14),
                    text_input("type here...", &self.text).on_input(Message::TextChanged),
                    text(format!("len={}", self.text.chars().count())),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(6)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into(),
            Some(SurfaceKind::NormalWindow) => container(
                column![
                    text("Normal xdg-shell window").size(20),
                    text("xdg-decoration requested: server-side (client_side_decorations = false)"),
                    button("Close").on_press(Message::Close(id)),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .padding(20)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into(),
            _ => container(
                row![
                    text("FoxyCat spike").size(14),
                    text(format!("clicks={}", self.count)).size(14),
                    button("+1").on_press(Message::Increment),
                    button("Open window").on_press(Message::OpenWindow),
                    button("Extra layer").on_press(Message::OpenExtraLayer),
                    button("Lock test").on_press(Message::Lock),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([0, 8])
            .center_y(Length::Fill)
            .into(),
        }
    }

    fn title(&self, id: Id) -> Option<String> {
        match self.windows.get(&id) {
            Some(SurfaceKind::NormalWindow) => Some("FoxyCat Spike Window".to_owned()),
            _ => None,
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::window::close_events().map(Message::WindowClosed),
            iced::window::close_requests().map(Message::CloseRequested),
            self.shell_events.listen().map(Message::Shell),
        ])
    }
}

fn main() -> Result<(), iced_exwlshell::Error> {
    let (shell_broadcast, shell_events) = iced_wayland_subscriber::shell::channel();
    eprintln!("[spike] starting iced_exwlshell spike");

    let boot = move || {
        let mut state = Spike::new(shell_events.clone());
        let (window_id, window_task) = Message::base_window_open(IcedXdgWindowSettings {
            app_id: Some("foxycat-spike".to_owned()),
            client_side_decorations: false,
            ..Default::default()
        });
        state.windows.insert(window_id, SurfaceKind::NormalWindow);
        let (layer_id, layer_task) = Message::layershell_open(NewLayerShellSettings {
            anchor: Anchor::Bottom | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            exclusive_zone: Some(36),
            size: LayerSize::fill_width(36),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::LastOutput,
            ..Default::default()
        });
        state.windows.insert(layer_id, SurfaceKind::ExtraLayer);
        eprintln!(
            "[spike] boot tasks: normal window={window_id:?}, extra layer={layer_id:?}"
        );
        (state, Task::batch([window_task, layer_task]))
    };

    daemon(
        boot,
        "foxycat-iced-spike",
        Spike::update,
        Spike::view,
    )
    .title(Spike::title)
    .subscription(Spike::subscription)
    .theme(|_: &Spike, _: Id| Theme::Dark)
    .on_new_shell(|info: ShellInfo| {
        eprintln!(
            "[spike] on_new_shell: kind={:?} window={:?}",
            info.shell, info.window
        );
        if matches!(info.shell, ShellType::SessionLock) {
            eprintln!("[spike] session lock surface appeared");
        }
        None
    })
    .wl_settings(ExWlSettings {
        layer_settings: LayerShellSettings {
            anchor: Anchor::Top | Anchor::Left | Anchor::Right,
            layer: Layer::Top,
            exclusive_zone: 32,
            size: LayerSize::fill_width(32),
            keyboard_interactivity: KeyboardInteractivity::None,
            start_mode: StartMode::AllScreens,
            ..Default::default()
        },
        shell_broadcast,
        ..Default::default()
    })
    .run()
}
