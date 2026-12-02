// SPDX-License-Identifier: MPL-2.0

//! The `tinystream:ext` bindings. Each registry is a world of its own, whose export macro an
//! `#[export]` calls in the extension's crate, so a component only exports what it implements.

wit_bindgen::generate!({
    path: "wit",
    inline: "
        package tinystream:sdk-host;

        world host {
            include tinystream:ext/host@0.1.0;
            import tinystream:ext/forms@0.1.0;
            import tinystream:ext/ui@0.1.0;
        }
    ",
    world: "tinystream:sdk-host/host",
    generate_all,
    generate_unused_types: true,
});

macro_rules! export_world {
    ($module:ident, $world:literal, $macro:literal, { $($interface:literal: $path:ident),* }) => {
        pub mod $module {
            wit_bindgen::generate!({
                path: "wit",
                inline: "
                    package tinystream:sdk;

                    world lifecycle { export tinystream:ext/lifecycle@0.1.0; }
                    world settings { export tinystream:ext/settings@0.1.0; }
                    world event-hook { export tinystream:ext/event-hook@0.1.0; }
                    world notifier { export tinystream:ext/notifier@0.1.0; }
                    world user-settings { export tinystream:ext/user-settings@0.1.0; }
                    world timer-handler { export tinystream:ext/timer-handler@0.1.0; }
                    world websocket-handler { export tinystream:ext/websocket-handler@0.1.0; }
                ",
                world: $world,
                pub_export_macro: true,
                export_macro_name: $macro,
                with: {
                    $($interface: crate::sys::bindings::tinystream::ext::$path,)*
                },
            });
        }
    };
}

export_world!(lifecycle, "tinystream:sdk/lifecycle", "export_lifecycle", {});
export_world!(settings, "tinystream:sdk/settings", "export_settings", { "tinystream:ext/forms@0.1.0": forms });
export_world!(event_hook, "tinystream:sdk/event-hook", "export_event_hook", { "tinystream:ext/types@0.1.0": types });
export_world!(notifier, "tinystream:sdk/notifier", "export_notifier", {
    "tinystream:ext/types@0.1.0": types,
    "tinystream:ext/forms@0.1.0": forms
});
export_world!(user_settings, "tinystream:sdk/user-settings", "export_user_settings", {
    "tinystream:ext/types@0.1.0": types,
    "tinystream:ext/forms@0.1.0": forms,
    "tinystream:ext/ui@0.1.0": ui
});
export_world!(timer_handler, "tinystream:sdk/timer-handler", "export_timer_handler", {});
export_world!(websocket_handler, "tinystream:sdk/websocket-handler", "export_websocket_handler", {
    "tinystream:ext/types@0.1.0": types,
    "tinystream:ext/websocket@0.1.0": websocket
});
