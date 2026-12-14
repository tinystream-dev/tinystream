// SPDX-License-Identifier: AGPL-3.0-or-later

wasmtime::component::bindgen!({
    path: "extensions/wit",
    inline: "
        package cobia:server;

        world server {
            include cobia:ext/extension@0.1.0;
            export cobia:ext/timer-handler@0.1.0;
            export cobia:ext/websocket-handler@0.1.0;
            export cobia:ext/event-hook@0.1.0;
            export cobia:ext/notifier@0.1.0;
            export cobia:ext/settings@0.1.0;
            export cobia:ext/user-settings@0.1.0;
        }
    ",
    world: "cobia:server/server",
});
