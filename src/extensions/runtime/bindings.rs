// SPDX-License-Identifier: AGPL-3.0-or-later

wasmtime::component::bindgen!({
    path: "extensions/wit",
    inline: "
        package tinystream:server;

        world server {
            include tinystream:ext/extension@0.1.0;
            export tinystream:ext/timer-handler@0.1.0;
            export tinystream:ext/websocket-handler@0.1.0;
            export tinystream:ext/event-hook@0.1.0;
            export tinystream:ext/notifier@0.1.0;
            export tinystream:ext/settings@0.1.0;
            export tinystream:ext/user-settings@0.1.0;
        }
    ",
    world: "tinystream:server/server",
});
