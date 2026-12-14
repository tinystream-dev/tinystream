// SPDX-License-Identifier: MPL-2.0

//! The `cobia:ext` bindings. Each registry is a world of its own, whose export macro an
//! `#[export]` calls in the extension's crate, so a component only exports what it implements.

wit_bindgen::generate!({
    path: "wit",
    inline: "
        package cobia:sdk-host;

        world host {
            include cobia:ext/host@0.1.0;
            import cobia:ext/forms@0.1.0;
            import cobia:ext/ui@0.1.0;
        }
    ",
    world: "cobia:sdk-host/host",
    generate_all,
    generate_unused_types: true,
});

macro_rules! export_world {
    ($module:ident, $world:literal, $macro:literal, { $($interface:literal: $path:ident),* }) => {
        pub mod $module {
            wit_bindgen::generate!({
                path: "wit",
                inline: "
                    package cobia:sdk;

                    world lifecycle { export cobia:ext/lifecycle@0.1.0; }
                    world settings { export cobia:ext/settings@0.1.0; }
                    world event-hook { export cobia:ext/event-hook@0.1.0; }
                    world notifier { export cobia:ext/notifier@0.1.0; }
                    world user-settings { export cobia:ext/user-settings@0.1.0; }
                    world timer-handler { export cobia:ext/timer-handler@0.1.0; }
                    world websocket-handler { export cobia:ext/websocket-handler@0.1.0; }
                ",
                world: $world,
                pub_export_macro: true,
                export_macro_name: $macro,
                with: {
                    $($interface: crate::sys::bindings::cobia::ext::$path,)*
                },
            });
        }
    };
}

export_world!(lifecycle, "cobia:sdk/lifecycle", "export_lifecycle", {});
export_world!(settings, "cobia:sdk/settings", "export_settings", { "cobia:ext/forms@0.1.0": forms });
export_world!(event_hook, "cobia:sdk/event-hook", "export_event_hook", { "cobia:ext/types@0.1.0": types });
export_world!(notifier, "cobia:sdk/notifier", "export_notifier", {
    "cobia:ext/types@0.1.0": types,
    "cobia:ext/forms@0.1.0": forms
});
export_world!(user_settings, "cobia:sdk/user-settings", "export_user_settings", {
    "cobia:ext/types@0.1.0": types,
    "cobia:ext/forms@0.1.0": forms,
    "cobia:ext/ui@0.1.0": ui
});
export_world!(timer_handler, "cobia:sdk/timer-handler", "export_timer_handler", {});
export_world!(websocket_handler, "cobia:sdk/websocket-handler", "export_websocket_handler", {
    "cobia:ext/types@0.1.0": types,
    "cobia:ext/websocket@0.1.0": websocket
});
