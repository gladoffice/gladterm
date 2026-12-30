//! `gladterm screenshot`
use super::{Answer, Order};
use crate::{
    capture::{Png, Scale},
    platform::{files::Place, portal, text::copied},
    tabs::{
        Tabs,
        layout::Rect,
        settings_window::SettingsWindow,
        tools::{BUSY, usual_place},
    },
};
use anyhow::{Context as _, Result, ensure};
use async_channel::Receiver;
use gladterm_control::{
    commands::{
        Code, Failure, FilePath,
        screenshot::{Color, InWindow, Picture, Which},
    },
    permission::Level,
};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, AsyncWindowContext, ClipboardItem, Context,
    Image, ImageFormat, Task, WeakEntity, Window,
};
use image::RgbImage;
use std::path::PathBuf;

const CANCELED: &str = "The user canceled it.";

/// Where and how to save a picture.
struct Output {
    file: Option<FilePath>,
    replace: bool,
    copy: bool,
}

/// A saved picture with the pixels per unit of the layout.
type Saved = (PathBuf, Option<f32>);

/// Choose the file and refuse early. `NewPicture` checks again when it saves.
fn place(file: Option<FilePath>, replace: bool, usual: Place) -> Result<Place> {
    let Some(FilePath(name)) = file else {
        return Ok(usual);
    };
    let path = PathBuf::from(&name);
    if path.is_dir() {
        return Ok(Place::Folder(name));
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        let error = "Pictures are PNG files. Use a name that ends in .png or an existing folder.";
        return Err(Failure::usage(error).into());
    }
    if !path.parent().is_some_and(std::path::Path::is_dir) {
        let error = format!("The folder of {name} does not exist.");
        return Err(Failure::missing(error).into());
    }
    if let Ok(info) = path.symlink_metadata() {
        ensure!(
            replace,
            "{name} exists. Choose another name or add --replace."
        );
        ensure!(info.is_file(), "{name} is not a file.");
    }
    Ok(Place::File { path, replace })
}

fn save(picture: &RgbImage, place: &Place) -> Result<PathBuf> {
    let mut file = Png::create(place)?;
    let mut writer = file.writer(picture.width(), picture.height())?;
    writer.write_image_data(picture.as_raw())?;
    writer.finish()?;
    file.save()
}

/// What a window shows now, and the pixels per unit of its layout.
#[cfg(target_os = "linux")]
async fn window_picture(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(RgbImage, f32)> {
    let picture = async {
        loop {
            let (sender, frame) = async_channel::bounded(1);
            window
                .update(cx, |_, w, _| {
                    w.on_next_frame(move |w, _| {
                        if sender.is_closed() {
                            return;
                        }
                        let scale = w.scale_factor();
                        // Draw now, so that the next frame is the one of this window.
                        w.refresh();
                        gpui_renderer_wgpu::capture_next_frame(move |frame| {
                            let _ = sender.try_send((frame, scale));
                        });
                    });
                    w.refresh();
                })
                .map_err(|_| Failure::missing("The window closed."))?;
            // A resize or another command can take the frame. Ask for the next one.
            if let Ok(frame) = frame.recv().await {
                return Ok::<_, Failure>(Some(frame));
            }
        }
    };
    let (frame, scale) = futures_lite::future::or(picture, async {
        // A window that is minimized or on another workspace draws no frame.
        async_io::Timer::after(std::time::Duration::from_secs(5)).await;
        Ok(None)
    })
    .await?
    .ok_or_else(|| {
        let error =
            "The window is not drawn now. Restore it if it is minimized or on another workspace.";
        Failure::new(Code::Failed, error)
    })?;
    cx.background_spawn(async move {
        let (width, height, pixels) = frame?.read()?;
        let picture = RgbImage::from_raw(width, height, pixels).context("Invalid picture")?;
        Ok((picture, scale))
    })
    .await
}

#[cfg(windows)]
async fn window_picture(window: AnyWindowHandle, cx: &mut AsyncApp) -> Result<(RgbImage, f32)> {
    use crate::platform::window::windows::{number, picture};
    let (number, scale) = window
        .update(cx, |_, w, _| (number(w), w.scale_factor()))
        .map_err(|_| Failure::missing("The window closed."))?;
    cx.background_spawn(async move { picture(number?) })
        .await
        .map(|picture| (picture, scale))
        .ok_or_else(|| {
            let error = "The window is not drawn now. Restore it if it is minimized.";
            Failure::new(Code::Failed, error).into()
        })
}

/// Metal keeps its frames to itself.
#[cfg(target_os = "macos")]
async fn window_picture(_: AnyWindowHandle, _: &mut AsyncApp) -> Result<(RgbImage, f32)> {
    let error = "Pictures of a window are not available on macOS yet. For a terminal use gladterm screenshot pane.";
    Err(Failure::new(Code::Failed, error).into())
}

fn crop(picture: &RgbImage, scale: f32, rect: Rect) -> RgbImage {
    let edge = |at: f32, most: u32| ((at * scale).round().max(0.) as u32).min(most);
    let (left, right) = (
        edge(rect.x, picture.width()),
        edge(rect.x + rect.w, picture.width()),
    );
    let (top, bottom) = (
        edge(rect.y, picture.height()),
        edge(rect.y + rect.h, picture.height()),
    );
    image::imageops::crop_imm(picture, left, top, right - left, bottom - top).to_image()
}

fn hex(rgb: [u8; 3]) -> String {
    let [r, g, b] = rgb;
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn same(a: Rect, b: Rect) -> bool {
    [a.x, a.y, a.w, a.h] == [b.x, b.y, b.w, b.h]
}

/// The rectangle around several panes.
fn bounds(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    rects.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect {
            x,
            y,
            w: (a.x + a.w).max(b.x + b.w) - x,
            h: (a.y + a.h).max(b.y + b.h) - y,
        }
    })
}

/// Cut a part out of the window. Look where it is before and after the frame,
/// so that a tab that changes in between is never saved in its place.
async fn part_picture(
    tabs: &WeakEntity<Tabs>,
    find: impl Fn(&Tabs) -> Result<Rect>,
    cx: &mut AsyncWindowContext,
) -> Result<(RgbImage, f32)> {
    let window = cx.window_handle();
    for _ in 0..5 {
        let before = tabs.update(cx, |tabs, _| find(tabs))??;
        let (picture, scale) = window_picture(window, cx).await?;
        let after = tabs.update(cx, |tabs, _| find(tabs))??;
        if same(before, after) {
            let part = crop(&picture, scale, after);
            ensure!(
                part.width() > 0 && part.height() > 0,
                "The pane is too small for a picture."
            );
            return Ok((part, scale));
        }
    }
    anyhow::bail!("The layout keeps changing. Try again.")
}

impl Tabs {
    pub(super) fn screenshot_command(
        &mut self,
        request: InWindow,
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Answer> {
        let focus = order.focus;
        match request {
            InWindow::Pane {
                file,
                all,
                replace,
                copy,
            } => {
                let pane = order.pane()?;
                let output = Output {
                    file,
                    replace,
                    copy,
                };
                let terminal = self
                    .terminal_in(pane)
                    .is_some_and(|page| !page.read(cx).in_chat());
                if all || terminal {
                    return self.save_picture(
                        output,
                        order,
                        None,
                        w,
                        cx,
                        async move |tabs, place, cx| {
                            let saved = tabs.update_in(cx, |tabs, w, cx| {
                                let scale = Scale::new(w.scale_factor());
                                tabs.export(pane, all, place, scale, cx)
                            })??;
                            let (path, scale) = saved.recv().await??;
                            Ok((path, Some(scale)))
                        },
                    );
                }
                self.save_picture(output, order, None, w, cx, async move |tabs, place, cx| {
                    let part = part_picture(&tabs, |tabs| tabs.visible_pane(pane), cx).await?;
                    write(part, place, cx).await
                })
            }
            InWindow::Tab {
                file,
                replace,
                copy,
            } => {
                let pane = order.pane()?;
                let panes = self.panes_of(self.tab_with(pane).ok_or_else(closed)?);
                let allowed = self.permit_tab(&panes, order, w, cx)?;
                let output = Output {
                    file,
                    replace,
                    copy,
                };
                self.save_picture(
                    output,
                    order,
                    Some(allowed),
                    w,
                    cx,
                    async move |tabs, place, cx| {
                        if focus {
                            tabs.update_in(cx, |tabs, w, cx| {
                                let index = tabs.tab_with(pane).ok_or_else(closed)?;
                                if index != tabs.group {
                                    if let Some(reason) = tabs.cannot_show(cx) {
                                        return Err(Failure::denied(reason));
                                    }
                                    let selected = tabs.groups[index].selected;
                                    tabs.select_view(selected, w, cx);
                                }
                                Ok(())
                            })??;
                        }
                        let part =
                            part_picture(&tabs, |tabs| tabs.visible_tab(pane, &panes), cx).await?;
                        write(part, place, cx).await
                    },
                )
            }
            InWindow::Window {
                file,
                of,
                replace,
                copy,
            } => {
                let window = self.picture_window(of, w, cx)?;
                let output = Output {
                    file,
                    replace,
                    copy,
                };
                self.save_picture(output, order, None, w, cx, async move |_, place, cx| {
                    let picture = window_picture(window, cx).await?;
                    write(picture, place, cx).await
                })
            }
            InWindow::Screen {
                file,
                replace,
                copy,
            } => {
                let output = Output {
                    file,
                    replace,
                    copy,
                };
                self.save_picture(output, order, None, w, cx, async move |tabs, place, cx| {
                    let saved = tabs.update(cx, |tabs, cx| {
                        let ask =
                            cx.background_spawn(async move { portal::screenshot(&place).await });
                        tabs.hold_tools(ask, cx)
                    })??;
                    let path = saved.recv().await??.context(CANCELED)?;
                    Ok((path, None))
                })
            }
            InWindow::Scroll { stop, copy } => {
                if stop && !self.scroll_shot_active() {
                    return Err(Failure::missing("No scroll select is running.").into());
                }
                ensure!(
                    stop || !self.scroll_shot_active(),
                    "Scroll select is already running. Stop it with --stop."
                );
                if !stop {
                    self.start_scroll_shot(w, cx);
                }
                let saved = self.await_scroll_shot().context(CANCELED)?;
                if stop {
                    self.stop_scroll_shot(cx);
                }
                // Whatever is copied during the capture is newer.
                let number = copy.then(crate::grid::begin_copy);
                let task = cx.spawn_in(w, async move |tabs, cx| {
                    let path = saved
                        .recv()
                        .await
                        .context(CANCELED)?
                        .map_err(anyhow::Error::msg)?;
                    report(&tabs, (path, None), number, cx).await
                });
                Answer::later(task, cx)
            }
            InWindow::Color { x, y, of } => {
                let window = self.picture_window(of, w, cx)?;
                let task = cx.spawn_in(w, async move |_, cx| {
                    let (picture, _) = window_picture(window, cx).await?;
                    let pixel = picture.get_pixel_checked(x, y).ok_or_else(|| {
                        let (w, h) = picture.dimensions();
                        Failure::usage(format!("The window has {w} x {h} pixels."))
                    })?;
                    Ok(Color {
                        color: hex(pixel.0),
                        copied: false,
                    })
                });
                Answer::later(task, cx)
            }
            InWindow::Pick { copy } => {
                let ask = cx.background_spawn(portal::pick_color());
                let picked = self.hold_tools(ask, cx)?;
                let task = cx.spawn(async move |_, cx| {
                    let [_, r, g, b] = picked.recv().await??.context(CANCELED)?.to_be_bytes();
                    let color = hex([r, g, b]);
                    let text = ClipboardItem::new_string(color.clone());
                    let copied = copy && cx.update(|cx| copied(text, cx));
                    Ok(Color { color, copied })
                });
                Answer::later(task, cx)
            }
        }
    }

    /// Check the permission and the file, make the picture and report it.
    fn save_picture(
        &mut self,
        output: Output,
        order: &Order,
        allowed: Option<Task<Result<(), Failure>>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        make: impl AsyncFnOnce(WeakEntity<Self>, Place, &mut AsyncWindowContext) -> Result<Saved>
        + 'static,
    ) -> Result<Answer> {
        // The desktop writes where a sandbox can forbid it. Only agents are asked.
        let written = output
            .file
            .as_ref()
            .map(|_| self.permit(order, Level::Input, None, w, cx))
            .transpose()?;
        let usual = usual_place(cx);
        let Output {
            file,
            replace,
            copy,
        } = output;
        let task = cx.spawn_in(w, async move |tabs, cx| {
            if let Some(allowed) = allowed {
                allowed.await?;
            }
            if let Some(written) = written {
                written.await?;
            }
            // Whatever is copied during the capture is newer.
            let number = copy.then(crate::grid::begin_copy);
            let place = cx
                .background_spawn(async move { place(file, replace, usual) })
                .await?;
            let saved = make(tabs.clone(), place, cx).await?;
            report(&tabs, saved, number, cx).await
        });
        Answer::later(task, cx)
    }

    /// Start a job of the Tools menu for a command. It ends by itself if the
    /// caller leaves, so the menu never stays busy.
    fn hold_tools<T: 'static>(
        &mut self,
        job: Task<Result<T>>,
        cx: &mut Context<Self>,
    ) -> Result<Receiver<Result<T>>> {
        ensure!(!self.capturing, BUSY);
        self.capturing = true;
        let (sender, result) = async_channel::bounded(1);
        cx.spawn(async move |tabs, cx| {
            let done = job.await;
            let _ = tabs.update(cx, |tabs, _| tabs.capturing = false);
            let _ = sender.try_send(done);
        })
        .detach();
        Ok(result)
    }

    /// Save a terminal or an open file or diff without the window.
    fn export(
        &mut self,
        pane: u64,
        all: bool,
        place: Place,
        scale: Scale,
        cx: &mut Context<Self>,
    ) -> Result<Receiver<Result<(PathBuf, f32)>>> {
        const NOTHING: &str = "This pane has nothing to save now.";
        ensure!(!self.capturing, BUSY);
        let job = if let Some(page) = self.terminal_in(pane) {
            ensure!(self.can_capture(page.entity_id(), cx), NOTHING);
            page.clone()
                .update(cx, |page, cx| page.capture(place, all, scale, cx))
        } else {
            let item = self.tools.get(&pane).ok_or_else(closed)?;
            let view = &self.docks.panes.get(item).ok_or_else(closed)?.view;
            ensure!(self.can_capture(view.entity_id(), cx), NOTHING);
            view.clone()
                .update(cx, |view, cx| view.capture(place, scale, cx))
        };
        self.hold_tools(job, cx)
    }

    fn picture_window(
        &self,
        of: Option<Which>,
        w: &Window,
        cx: &App,
    ) -> Result<AnyWindowHandle, Failure> {
        let missing = |name| Failure::missing(format!("The {name} window is not open."));
        match of.unwrap_or(Which::Main) {
            Which::Main => Ok(w.window_handle()),
            Which::Search => self
                .search
                .window()
                .map(Into::into)
                .ok_or_else(|| missing("search")),
            Which::Settings => SettingsWindow::find(cx)
                .map(Into::into)
                .ok_or_else(|| missing("Settings")),
        }
    }

    fn visible_pane(&self, pane: u64) -> Result<Rect> {
        self.tab_with(pane).ok_or_else(closed)?;
        let shown = self.geometry.panes.iter().find(|(key, _)| *key == pane);
        shown.map(|(_, rect)| *rect).ok_or_else(|| {
            let error = "This pane is not visible. Show it first or use --all.";
            Failure::new(Code::Failed, error).into()
        })
    }

    /// `allowed` are the panes that the permission covers.
    fn visible_tab(&self, pane: u64, allowed: &[u64]) -> Result<Rect> {
        let index = self.tab_with(pane).ok_or_else(closed)?;
        ensure!(
            index == self.group,
            "This tab is in the background. Add --focus to select it."
        );
        ensure!(
            self.panes_of(index) == allowed,
            "The tab has other panes now. Try again."
        );
        bounds(self.geometry.panes.iter().map(|(_, rect)| *rect))
            .context("This tab shows nothing now.")
    }

    fn panes_of(&self, index: usize) -> Vec<u64> {
        let mut panes = vec![];
        self.groups[index]
            .tree
            .for_each_pane(&mut |pane| panes.push(pane));
        panes
    }

    /// Ask once for all panes of a tab. A picture shows other terminals too.
    fn permit_tab(
        &self,
        panes: &[u64],
        order: &Order,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<(), Failure>>> {
        let single = match *panes {
            [pane] => self
                .terminal_in(pane)
                .filter(|page| page.read(cx).route.host().is_none())
                .map(|_| pane),
            _ => None,
        };
        self.permit(order, Level::Read, single, w, cx)
    }
}

fn closed() -> Failure {
    Failure::missing("The pane closed.")
}

async fn write(
    (picture, scale): (RgbImage, f32),
    place: Place,
    cx: &mut AsyncWindowContext,
) -> Result<Saved> {
    let path = cx
        .background_spawn(async move { save(&picture, &place) })
        .await?;
    Ok((path, Some(scale)))
}

/// Describe the saved file and copy it if it has the number of a copy.
async fn report(
    tabs: &WeakEntity<Tabs>,
    (path, scale): Saved,
    number: Option<u64>,
    cx: &mut AsyncWindowContext,
) -> Result<Picture> {
    let file = path.clone();
    let (size, bytes) = cx
        .background_spawn(async move {
            let size = image::image_dimensions(&file)?;
            let bytes = number.map(|_| std::fs::read(&file)).transpose()?;
            Ok::<_, anyhow::Error>((size, bytes))
        })
        .await?;
    // Something newer in the clipboard stays there.
    let bytes = bytes.filter(|_| number.is_some_and(crate::grid::is_last_copy));
    let copied = match bytes {
        Some(bytes) => {
            let picture = Image::from_bytes(ImageFormat::Png, bytes);
            tabs.update(cx, |_, cx| copied(ClipboardItem::new_image(&picture), cx))?
        }
        None => false,
    };
    Ok(Picture {
        path: path.display().to_string(),
        width: size.0,
        height: size.1,
        scale,
        copied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_only_replaced_when_asked_to() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| Some(FilePath(dir.path().join(name).display().to_string()));
        let usual = || Place::Folder(String::new());
        let check = |name, replace| place(file(name), replace, usual());
        let code = |e: anyhow::Error| e.downcast::<Failure>().map(|f| f.code).ok();
        assert!(matches!(
            check("a.PNG", false),
            Ok(Place::File { replace: false, .. })
        ));
        assert!(matches!(check("", false), Ok(Place::Folder(path)) if !path.is_empty()));
        assert!(matches!(place(None, true, usual()), Ok(Place::Folder(path)) if path.is_empty()));
        assert_eq!(code(check("a.jpg", true).unwrap_err()), Some(Code::Usage));
        assert_eq!(
            code(check("no/a.png", true).unwrap_err()),
            Some(Code::Missing)
        );
        std::fs::write(dir.path().join("b.png"), "mine").unwrap();
        assert!(
            check("b.png", false)
                .unwrap_err()
                .to_string()
                .contains("--replace")
        );
        assert!(matches!(
            check("b.png", true),
            Ok(Place::File { replace: true, .. })
        ));
        crate::platform::files::symlink(dir.path().join("b.png"), dir.path().join("c.png"))
            .unwrap();
        assert!(check("c.png", true).is_err());
    }

    #[test]
    fn a_pane_is_cut_out_in_pixels() {
        let picture = RgbImage::from_fn(30, 30, |x, y| image::Rgb([x as u8, y as u8, 0]));
        let rect = |x, y, w, h| Rect { x, y, w, h };
        let part = crop(&picture, 1.5, rect(2., 4., 10., 6.));
        assert_eq!(part.dimensions(), (15, 9));
        assert_eq!(hex(part.get_pixel(0, 0).0), "#030600");
        assert_eq!(
            crop(&picture, 1., rect(20., 25., 90., 90.)).dimensions(),
            (10, 5)
        );
        let whole = bounds([rect(5., 0., 5., 9.), rect(0., 3., 4., 4.)].into_iter()).unwrap();
        assert!(same(whole, rect(0., 0., 10., 9.)));
    }
}
