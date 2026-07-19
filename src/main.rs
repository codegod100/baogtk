mod api;

use adw::prelude::*;
use api::{Client, SecretData};
use gtk::gdk::Display;
use gtk::glib;
use gtk::CssProvider;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const APP_ID: &str = "org.openbao.baogtk";

struct AppState {
    client: Option<Client>,
    mount: String,
    current_path: String,
    /// Prefixed folder path while browsing (no trailing slash except empty).
    folder: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            client: None,
            mount: "secret".into(),
            current_path: String::new(),
            folder: String::new(),
        }
    }
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    load_css();
    ensure_icon_search_path();

    let state = Rc::new(RefCell::new(AppState::default()));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("BaoGTK — OpenBao")
        .icon_name(APP_ID)
        .default_width(960)
        .default_height(640)
        .build();

    let toast_overlay = adw::ToastOverlay::new();
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    toast_overlay.set_child(Some(&stack));
    window.set_content(Some(&toast_overlay));

    // ── Connect page ──────────────────────────────────────────────
    let connect_page = build_connect_page();
    stack.add_named(&connect_page.root, Some("connect"));

    // ── Main page ─────────────────────────────────────────────────
    let main_page = build_main_page();
    stack.add_named(&main_page.root, Some("main"));
    stack.set_visible_child_name("connect");

    // Prefill from environment (OpenBao / Vault conventions)
    if let Ok(addr) = std::env::var("BAO_ADDR").or_else(|_| std::env::var("VAULT_ADDR")) {
        connect_page.address.set_text(&addr);
    } else {
        connect_page.address.set_text("http://127.0.0.1:8200");
    }
    if let Ok(token) = std::env::var("BAO_TOKEN").or_else(|_| std::env::var("VAULT_TOKEN")) {
        connect_page.token.set_text(&token);
    } else if let Ok(path) = std::env::var("BAO_TOKEN_PATH")
        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.vault-token")))
    {
        if let Ok(token) = std::fs::read_to_string(&path) {
            connect_page.token.set_text(token.trim());
        }
    }

    // Connect button
    {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        let toast = toast_overlay.clone();
        let address = connect_page.address.clone();
        let token = connect_page.token.clone();
        let status = connect_page.status.clone();
        let connect_btn = connect_page.connect_btn.clone();
        let mount_label = main_page.mount_label.clone();
        let secret_list = main_page.secret_list.clone();
        let detail_stack = main_page.detail_stack.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let path_entry = main_page.path_entry.clone();

        connect_page.connect_btn.connect_clicked(move |_| {
            let addr = address.text();
            let tok = token.text();
            if addr.is_empty() || tok.is_empty() {
                status.set_text("Address and token are required.");
                return;
            }

            connect_btn.set_sensitive(false);
            status.set_text("Connecting…");

            let client = match Client::new(&addr, &tok) {
                Ok(c) => c,
                Err(e) => {
                    status.set_text(&format!("Failed: {e}"));
                    connect_btn.set_sensitive(true);
                    return;
                }
            };

            match client.health() {
                Ok(h) => {
                    if h.sealed {
                        status.set_text("Server is sealed.");
                        connect_btn.set_sensitive(true);
                        return;
                    }
                    if !h.initialized {
                        status.set_text("Server is not initialized.");
                        connect_btn.set_sensitive(true);
                        return;
                    }
                }
                Err(e) => {
                    status.set_text(&format!("Health check failed: {e}"));
                    connect_btn.set_sensitive(true);
                    return;
                }
            }

            if let Err(e) = client.lookup_self() {
                status.set_text(&format!("Token invalid: {e}"));
                connect_btn.set_sensitive(true);
                return;
            }

            let mount = match client.default_kv_mount() {
                Ok(m) => m,
                Err(e) => {
                    status.set_text(&format!("{e}"));
                    connect_btn.set_sensitive(true);
                    return;
                }
            };

            {
                let mut s = state.borrow_mut();
                s.client = Some(client);
                s.mount = mount.clone();
                s.folder.clear();
                s.current_path.clear();
            }

            mount_label.set_text(&format!("Mount: {mount}/"));
            path_entry.set_text("");
            breadcrumb.set_text("/");
            clear_list(&secret_list);
            detail_stack.set_visible_child_name("empty");
            stack.set_visible_child_name("main");
            connect_btn.set_sensitive(true);
            status.set_text("");

            refresh_list(
                &state,
                &secret_list,
                &toast,
                &breadcrumb,
                &detail_stack,
            );
        });
    }

    // Disconnect
    {
        let state = Rc::clone(&state);
        let stack = stack.clone();
        main_page.disconnect_btn.connect_clicked(move |_| {
            *state.borrow_mut() = AppState::default();
            stack.set_visible_child_name("connect");
        });
    }

    // Refresh
    {
        let state = Rc::clone(&state);
        let secret_list = main_page.secret_list.clone();
        let toast = toast_overlay.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();
        main_page.refresh_btn.connect_clicked(move |_| {
            refresh_list(
                &state,
                &secret_list,
                &toast,
                &breadcrumb,
                &detail_stack,
            );
        });
    }

    // Up folder
    {
        let state = Rc::clone(&state);
        let secret_list = main_page.secret_list.clone();
        let toast = toast_overlay.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();
        main_page.up_btn.connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            if s.folder.is_empty() {
                return;
            }
            if let Some(idx) = s.folder.rfind('/') {
                s.folder = s.folder[..idx].to_string();
            } else {
                s.folder.clear();
            }
            s.current_path.clear();
            drop(s);
            detail_stack.set_visible_child_name("empty");
            refresh_list(
                &state,
                &secret_list,
                &toast,
                &breadcrumb,
                &detail_stack,
            );
        });
    }

    // List row activation
    {
        let state = Rc::clone(&state);
        let secret_list = main_page.secret_list.clone();
        let toast = toast_overlay.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();
        let path_entry = main_page.path_entry.clone();
        let kv_box = main_page.kv_box.clone();
        let meta_label = main_page.meta_label.clone();
        let reveal_values = main_page.reveal_values.clone();

        main_page.secret_list.connect_row_activated(move |_, row| {
            let Some(name) = row_name(row) else { return };

            if name.ends_with('/') {
                // Enter folder
                let mut s = state.borrow_mut();
                let folder_name = name.trim_end_matches('/');
                if s.folder.is_empty() {
                    s.folder = folder_name.to_string();
                } else {
                    s.folder = format!("{}/{}", s.folder, folder_name);
                }
                s.current_path.clear();
                drop(s);
                detail_stack.set_visible_child_name("empty");
                refresh_list(
                    &state,
                    &secret_list,
                    &toast,
                    &breadcrumb,
                    &detail_stack,
                );
                return;
            }

            // Load secret
            let (client, mount, full_path) = {
                let s = state.borrow();
                let Some(client) = s.client.clone() else { return };
                let full = if s.folder.is_empty() {
                    name.clone()
                } else {
                    format!("{}/{}", s.folder, name)
                };
                (client, s.mount.clone(), full)
            };

            match client.read_secret(&mount, &full_path) {
                Ok(secret) => {
                    state.borrow_mut().current_path = full_path.clone();
                    path_entry.set_text(&full_path);
                    populate_kv(&kv_box, &secret, reveal_values.is_active());
                    let mut meta = String::new();
                    if let Some(v) = secret.version {
                        meta.push_str(&format!("version {v}"));
                    }
                    if let Some(t) = &secret.created_time {
                        if !meta.is_empty() {
                            meta.push_str(" · ");
                        }
                        meta.push_str(t);
                    }
                    meta_label.set_text(&meta);
                    detail_stack.set_visible_child_name("detail");
                }
                Err(e) => {
                    show_toast(&toast, &format!("Read failed: {e}"));
                }
            }
        });
    }

    // Toggle reveal values
    {
        let kv_box = main_page.kv_box.clone();
        let state = Rc::clone(&state);
        let toast = toast_overlay.clone();
        main_page.reveal_values.connect_toggled(move |toggle| {
            let s = state.borrow();
            let Some(client) = s.client.clone() else { return };
            if s.current_path.is_empty() {
                return;
            }
            let mount = s.mount.clone();
            let path = s.current_path.clone();
            drop(s);
            match client.read_secret(&mount, &path) {
                Ok(secret) => populate_kv(&kv_box, &secret, toggle.is_active()),
                Err(e) => show_toast(&toast, &format!("Reload failed: {e}")),
            }
        });
    }

    // New secret
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        let secret_list = main_page.secret_list.clone();
        let toast = toast_overlay.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();
        let path_entry = main_page.path_entry.clone();

        main_page.new_btn.connect_clicked(move |_| {
            let dialog = adw::AlertDialog::builder()
                .heading("New secret")
                .body("Path relative to current folder. Key=value pairs, one per line.")
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("create", "Create");
            dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
            dialog.set_default_response(Some("create"));
            dialog.set_close_response("cancel");

            let path_row = adw::EntryRow::builder().title("Path").build();
            let data_view = gtk::TextView::new();
            data_view.set_wrap_mode(gtk::WrapMode::WordChar);
            data_view.set_monospace(true);
            data_view.set_top_margin(8);
            data_view.set_bottom_margin(8);
            data_view.set_left_margin(8);
            data_view.set_right_margin(8);
            data_view.buffer().set_text("key=value\n");

            let scrolled = gtk::ScrolledWindow::builder()
                .min_content_height(140)
                .vexpand(true)
                .child(&data_view)
                .build();
            scrolled.add_css_class("card");

            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 12);
            box_.set_margin_top(12);
            box_.append(&path_row);
            box_.append(&scrolled);
            dialog.set_extra_child(Some(&box_));

            let state = Rc::clone(&state);
            let secret_list = secret_list.clone();
            let toast = toast.clone();
            let breadcrumb = breadcrumb.clone();
            let detail_stack = detail_stack.clone();
            let path_entry = path_entry.clone();
            let data_view = data_view.clone();

            dialog.connect_response(None, move |_, response| {
                if response != "create" {
                    return;
                }
                let rel = path_row.text().to_string();
                if rel.trim().is_empty() {
                    show_toast(&toast, "Path is required");
                    return;
                }
                let buffer = data_view.buffer();
                let start = buffer.start_iter();
                let end = buffer.end_iter();
                let text = buffer.text(&start, &end, false);
                let data = parse_kv_lines(&text);
                if data.is_empty() {
                    show_toast(&toast, "Add at least one key=value line");
                    return;
                }

                let (client, mount, full_path) = {
                    let s = state.borrow();
                    let Some(client) = s.client.clone() else { return };
                    let full = if s.folder.is_empty() {
                        rel.trim().trim_matches('/').to_string()
                    } else {
                        format!("{}/{}", s.folder, rel.trim().trim_matches('/'))
                    };
                    (client, s.mount.clone(), full)
                };

                match client.write_secret(&mount, &full_path, &data) {
                    Ok(()) => {
                        show_toast(&toast, &format!("Wrote {full_path}"));
                        path_entry.set_text(&full_path);
                        state.borrow_mut().current_path = full_path;
                        refresh_list(
                            &state,
                            &secret_list,
                            &toast,
                            &breadcrumb,
                            &detail_stack,
                        );
                    }
                    Err(e) => show_toast(&toast, &format!("Write failed: {e}")),
                }
            });

            dialog.present(Some(&window));
        });
    }

    // Save secret (edit current)
    {
        let state = Rc::clone(&state);
        let kv_box = main_page.kv_box.clone();
        let toast = toast_overlay.clone();
        let secret_list = main_page.secret_list.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();

        main_page.save_btn.connect_clicked(move |_| {
            let data = collect_kv_from_box(&kv_box);
            let (client, mount, path) = {
                let s = state.borrow();
                let Some(client) = s.client.clone() else { return };
                if s.current_path.is_empty() {
                    show_toast(&toast, "No secret selected");
                    return;
                }
                (client, s.mount.clone(), s.current_path.clone())
            };

            match client.write_secret(&mount, &path, &data) {
                Ok(()) => {
                    show_toast(&toast, "Saved");
                    refresh_list(
                        &state,
                        &secret_list,
                        &toast,
                        &breadcrumb,
                        &detail_stack,
                    );
                }
                Err(e) => show_toast(&toast, &format!("Save failed: {e}")),
            }
        });
    }

    // Delete secret
    {
        let state = Rc::clone(&state);
        let window = window.clone();
        let toast = toast_overlay.clone();
        let secret_list = main_page.secret_list.clone();
        let breadcrumb = main_page.breadcrumb.clone();
        let detail_stack = main_page.detail_stack.clone();
        let path_entry = main_page.path_entry.clone();

        main_page.delete_btn.connect_clicked(move |_| {
            let path = {
                let s = state.borrow();
                if s.current_path.is_empty() {
                    show_toast(&toast, "No secret selected");
                    return;
                }
                s.current_path.clone()
            };

            let dialog = adw::AlertDialog::builder()
                .heading("Delete secret?")
                .body(format!(
                    "Permanently delete “{path}” and all versions? This cannot be undone."
                ))
                .build();
            dialog.add_response("cancel", "Cancel");
            dialog.add_response("delete", "Delete");
            dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
            dialog.set_default_response(Some("cancel"));
            dialog.set_close_response("cancel");

            let state = Rc::clone(&state);
            let toast = toast.clone();
            let secret_list = secret_list.clone();
            let breadcrumb = breadcrumb.clone();
            let detail_stack = detail_stack.clone();
            let path_entry = path_entry.clone();

            dialog.connect_response(None, move |_, response| {
                if response != "delete" {
                    return;
                }
                let (client, mount, path) = {
                    let s = state.borrow();
                    let Some(client) = s.client.clone() else { return };
                    (client, s.mount.clone(), s.current_path.clone())
                };
                match client.destroy_secret(&mount, &path) {
                    Ok(()) => {
                        show_toast(&toast, "Deleted");
                        state.borrow_mut().current_path.clear();
                        path_entry.set_text("");
                        detail_stack.set_visible_child_name("empty");
                        refresh_list(
                            &state,
                            &secret_list,
                            &toast,
                            &breadcrumb,
                            &detail_stack,
                        );
                    }
                    Err(e) => show_toast(&toast, &format!("Delete failed: {e}")),
                }
            });

            dialog.present(Some(&window));
        });
    }

    // Copy path
    {
        let path_entry = main_page.path_entry.clone();
        let toast = toast_overlay.clone();
        main_page.copy_path_btn.connect_clicked(move |_| {
            let path = path_entry.text();
            if path.is_empty() {
                return;
            }
            if let Some(display) = Display::default() {
                display.clipboard().set_text(&path);
                show_toast(&toast, "Path copied");
            }
        });
    }

    window.present();
}

// ── UI builders ───────────────────────────────────────────────────

struct ConnectPage {
    root: adw::ToolbarView,
    address: adw::EntryRow,
    token: adw::PasswordEntryRow,
    connect_btn: gtk::Button,
    status: gtk::Label,
}

fn build_connect_page() -> ConnectPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let clamp = adw::Clamp::builder().maximum_size(420).build();
    clamp.set_margin_top(48);
    clamp.set_margin_bottom(24);
    clamp.set_margin_start(24);
    clamp.set_margin_end(24);

    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 18);
    clamp.set_child(Some(&box_));

    let title = gtk::Label::builder()
        .label("BaoGTK")
        .css_classes(["title-1"])
        .build();
    let subtitle = gtk::Label::builder()
        .label("Simple OpenBao secrets client")
        .css_classes(["dim-label"])
        .build();

    let list = gtk::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk::SelectionMode::None);

    let address = adw::EntryRow::builder()
        .title("Server address")
        .text("http://127.0.0.1:8200")
        .build();
    address.set_input_purpose(gtk::InputPurpose::Url);

    let token = adw::PasswordEntryRow::builder()
        .title("Token")
        .build();

    list.append(&address);
    list.append(&token);

    let connect_btn = gtk::Button::builder()
        .label("Connect")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Center)
        .build();
    connect_btn.set_size_request(160, -1);

    let status = gtk::Label::builder()
        .wrap(true)
        .css_classes(["dim-label"])
        .halign(gtk::Align::Center)
        .build();

    let hint = gtk::Label::builder()
        .label("Uses BAO_ADDR / BAO_TOKEN when set.\nCompatible with Vault-style KV v2 mounts.")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .css_classes(["dim-label", "caption"])
        .build();

    box_.append(&title);
    box_.append(&subtitle);
    box_.append(&list);
    box_.append(&connect_btn);
    box_.append(&status);
    box_.append(&hint);

    toolbar.set_content(Some(&clamp));

    ConnectPage {
        root: toolbar,
        address,
        token,
        connect_btn,
        status,
    }
}

struct MainPage {
    root: adw::ToolbarView,
    mount_label: gtk::Label,
    breadcrumb: gtk::Label,
    secret_list: gtk::ListBox,
    detail_stack: gtk::Stack,
    path_entry: gtk::Entry,
    meta_label: gtk::Label,
    kv_box: gtk::Box,
    reveal_values: gtk::ToggleButton,
    refresh_btn: gtk::Button,
    up_btn: gtk::Button,
    new_btn: gtk::Button,
    save_btn: gtk::Button,
    delete_btn: gtk::Button,
    disconnect_btn: gtk::Button,
    copy_path_btn: gtk::Button,
}

fn build_main_page() -> MainPage {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();

    let disconnect_btn = icon_button("application-exit-symbolic", "Disconnect");
    header.pack_start(&disconnect_btn);

    let refresh_btn = icon_button("view-refresh-symbolic", "Refresh");
    header.pack_end(&refresh_btn);

    // Flat like refresh/disconnect — suggested-action made the plus look off-weight
    let new_btn = icon_button("list-add-symbolic", "New secret");
    header.pack_end(&new_btn);

    toolbar.add_top_bar(&header);

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_shrink_start_child(false);
    paned.set_resize_start_child(false);
    paned.set_position(280);

    // Sidebar
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.set_size_request(220, -1);

    let side_header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    side_header.set_margin_start(12);
    side_header.set_margin_end(8);
    side_header.set_margin_top(8);
    side_header.set_margin_bottom(4);

    let mount_label = gtk::Label::builder()
        .label("Mount: secret/")
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["caption", "dim-label"])
        .build();

    let up_btn = icon_button("go-up-symbolic", "Parent folder");
    up_btn.add_css_class("flat");

    side_header.append(&mount_label);
    side_header.append(&up_btn);

    let breadcrumb = gtk::Label::builder()
        .label("/")
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(8)
        .css_classes(["heading"])
        .build();

    let secret_list = gtk::ListBox::new();
    secret_list.add_css_class("navigation-sidebar");
    secret_list.set_selection_mode(gtk::SelectionMode::Single);
    secret_list.set_vexpand(true);

    let scrolled_list = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&secret_list)
        .build();

    side.append(&side_header);
    side.append(&breadcrumb);
    side.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    side.append(&scrolled_list);

    // Detail
    let detail_stack = gtk::Stack::new();

    let empty = adw::StatusPage::builder()
        .icon_name("dialog-password-symbolic")
        .title("No secret selected")
        .description("Choose a secret from the list, or create a new one.")
        .build();
    detail_stack.add_named(&empty, Some("empty"));

    let detail = gtk::Box::new(gtk::Orientation::Vertical, 12);
    detail.set_margin_start(18);
    detail.set_margin_end(18);
    detail.set_margin_top(12);
    detail.set_margin_bottom(18);

    let path_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let path_entry = gtk::Entry::builder()
        .editable(false)
        .hexpand(true)
        .placeholder_text("secret path")
        .build();
    path_entry.add_css_class("title-3");

    let copy_path_btn = icon_button("edit-copy-symbolic", "Copy path");
    copy_path_btn.add_css_class("flat");

    path_row.append(&path_entry);
    path_row.append(&copy_path_btn);

    let meta_label = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .build();

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let reveal_values = gtk::ToggleButton::builder()
        .label("Show values")
        .build();
    let save_btn = gtk::Button::builder()
        .label("Save")
        .css_classes(["suggested-action"])
        .build();
    let delete_btn = gtk::Button::builder()
        .label("Delete")
        .css_classes(["destructive-action"])
        .build();
    actions.append(&reveal_values);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    actions.append(&spacer);
    actions.append(&save_btn);
    actions.append(&delete_btn);

    let kv_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let kv_scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&kv_box)
        .build();

    detail.append(&path_row);
    detail.append(&meta_label);
    detail.append(&actions);
    detail.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    detail.append(&kv_scroll);

    detail_stack.add_named(&detail, Some("detail"));
    detail_stack.set_visible_child_name("empty");

    paned.set_start_child(Some(&side));
    paned.set_end_child(Some(&detail_stack));
    toolbar.set_content(Some(&paned));

    MainPage {
        root: toolbar,
        mount_label,
        breadcrumb,
        secret_list,
        detail_stack,
        path_entry,
        meta_label,
        kv_box,
        reveal_values,
        refresh_btn,
        up_btn,
        new_btn,
        save_btn,
        delete_btn,
        disconnect_btn,
        copy_path_btn,
    }
}

// ── Helpers ───────────────────────────────────────────────────────

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(
        r#"
        .kv-key {
            font-family: monospace;
            min-width: 120px;
        }
        .kv-value {
            font-family: monospace;
        }
        "#,
    );
    if let Some(display) = Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Prefer installed / bundled hicolor icons (we ship symbolic SVGs under
/// `data/share/icons/hicolor/scalable/actions/` so NixOS without Adwaita still
/// gets proper toolbar glyphs instead of missing-icon boxes or emoji fallbacks).
fn ensure_icon_search_path() {
    let Some(display) = Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);

    // env! is compile-time (works for `cargo run`); cwd covers other launch styles.
    let candidates = [
        Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/share/icons")),
        std::env::current_dir()
            .ok()
            .map(|p| p.join("data/share/icons")),
    ];

    for path in candidates.into_iter().flatten() {
        if path.is_dir() {
            theme.add_search_path(&path);
        }
    }
}

fn icon_button(icon_name: &str, tooltip: &str) -> gtk::Button {
    let btn = gtk::Button::from_icon_name(icon_name);
    btn.set_tooltip_text(Some(tooltip));
    btn.add_css_class("flat");
    btn
}

fn themed_image(icon_name: &str) -> gtk::Image {
    gtk::Image::from_icon_name(icon_name)
}

fn show_toast(overlay: &adw::ToastOverlay, msg: &str) {
    overlay.add_toast(adw::Toast::new(msg));
}

fn clear_list(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn row_name(row: &gtk::ListBoxRow) -> Option<String> {
    // Layout: [icon] [name label] [optional chevron]
    row.child()
        .and_then(|c| c.downcast::<gtk::Box>().ok())
        .and_then(|b| b.first_child())
        .and_then(|c| c.next_sibling())
        .and_then(|c| c.downcast::<gtk::Label>().ok())
        .map(|l| l.text().to_string())
}

fn refresh_list(
    state: &Rc<RefCell<AppState>>,
    list: &gtk::ListBox,
    toast: &adw::ToastOverlay,
    breadcrumb: &gtk::Label,
    _detail_stack: &gtk::Stack,
) {
    let (client, mount, folder) = {
        let s = state.borrow();
        let Some(client) = s.client.clone() else { return };
        (client, s.mount.clone(), s.folder.clone())
    };

    let crumb = if folder.is_empty() {
        "/".to_string()
    } else {
        format!("/{folder}")
    };
    breadcrumb.set_text(&crumb);

    clear_list(list);

    match client.list_secrets(&mount, &folder) {
        Ok(keys) => {
            if keys.is_empty() {
                let row = gtk::ListBoxRow::new();
                row.set_sensitive(false);
                let label = gtk::Label::builder()
                    .label("(empty)")
                    .css_classes(["dim-label"])
                    .margin_start(12)
                    .margin_top(8)
                    .margin_bottom(8)
                    .xalign(0.0)
                    .build();
                row.set_child(Some(&label));
                list.append(&row);
                return;
            }

            for key in keys {
                let is_folder = key.ends_with('/');
                let row = gtk::ListBoxRow::new();
                let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                box_.set_margin_start(8);
                box_.set_margin_end(8);
                box_.set_margin_top(6);
                box_.set_margin_bottom(6);

                let icon = themed_image(if is_folder {
                    "folder-symbolic"
                } else {
                    "dialog-password-symbolic"
                });
                let label = gtk::Label::builder()
                    .label(&key)
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build();

                box_.append(&icon);
                box_.append(&label);
                if is_folder {
                    box_.append(&themed_image("go-next-symbolic"));
                }
                row.set_child(Some(&box_));
                list.append(&row);
            }
        }
        Err(e) => {
            // 403/404 empty dirs are already handled; show other errors
            show_toast(toast, &format!("List failed: {e}"));
        }
    }
}

fn populate_kv(container: &gtk::Box, secret: &SecretData, show_values: bool) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }

    if secret.data.is_empty() {
        let label = gtk::Label::builder()
            .label("No key/value pairs")
            .css_classes(["dim-label"])
            .halign(gtk::Align::Start)
            .build();
        container.append(&label);
        return;
    }

    for (key, value) in &secret.data {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.add_css_class("card");
        row.set_margin_bottom(2);
        row.set_margin_start(2);
        row.set_margin_end(2);

        let key_entry = gtk::Entry::builder()
            .text(key)
            .css_classes(["kv-key"])
            .width_chars(16)
            .build();

        let val_entry = gtk::Entry::builder()
            .text(value)
            .hexpand(true)
            .css_classes(["kv-value"])
            .visibility(show_values)
            .build();

        let copy_btn = icon_button("edit-copy-symbolic", "Copy value");
        {
            let val_entry = val_entry.clone();
            copy_btn.connect_clicked(move |_| {
                if let Some(display) = Display::default() {
                    display.clipboard().set_text(&val_entry.text());
                }
            });
        }

        let remove_btn = icon_button("user-trash-symbolic", "Remove key");
        {
            let row = row.clone();
            let container = container.clone();
            remove_btn.connect_clicked(move |_| {
                container.remove(&row);
            });
        }

        row.append(&key_entry);
        row.append(&val_entry);
        row.append(&copy_btn);
        row.append(&remove_btn);
        container.append(&row);
    }

    // Add key button
    let add_btn = gtk::Button::builder()
        .label("Add key")
        .halign(gtk::Align::Start)
        .css_classes(["flat"])
        .margin_top(6)
        .build();
    {
        let container = container.clone();
        let show = show_values;
        add_btn.connect_clicked(move |btn| {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            row.add_css_class("card");
            row.set_margin_bottom(2);

            let key_entry = gtk::Entry::builder()
                .placeholder_text("key")
                .css_classes(["kv-key"])
                .width_chars(16)
                .build();
            let val_entry = gtk::Entry::builder()
                .placeholder_text("value")
                .hexpand(true)
                .css_classes(["kv-value"])
                .visibility(show)
                .build();
            let copy_btn = icon_button("edit-copy-symbolic", "Copy value");
            {
                let val_entry = val_entry.clone();
                copy_btn.connect_clicked(move |_| {
                    if let Some(display) = Display::default() {
                        display.clipboard().set_text(&val_entry.text());
                    }
                });
            }
            let remove_btn = icon_button("user-trash-symbolic", "Remove key");
            {
                let row = row.clone();
                let container = container.clone();
                remove_btn.connect_clicked(move |_| {
                    container.remove(&row);
                });
            }

            row.append(&key_entry);
            row.append(&val_entry);
            row.append(&copy_btn);
            row.append(&remove_btn);
            container.insert_child_after(&row, btn.prev_sibling().as_ref());
        });
    }
    container.append(&add_btn);
}

fn collect_kv_from_box(container: &gtk::Box) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut child = container.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        let Ok(row) = widget.downcast::<gtk::Box>() else {
            continue;
        };
        let Some(key_w) = row.first_child() else { continue };
        let Ok(key_entry) = key_w.downcast::<gtk::Entry>() else {
            continue;
        };
        let Some(val_w) = key_entry.next_sibling() else { continue };
        let Ok(val_entry) = val_w.downcast::<gtk::Entry>() else {
            continue;
        };
        let key = key_entry.text().to_string();
        if key.trim().is_empty() {
            continue;
        }
        map.insert(key, val_entry.text().to_string());
    }
    map
}

fn parse_kv_lines(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                map.insert(k.to_string(), v.trim().to_string());
            }
        }
    }
    map
}


