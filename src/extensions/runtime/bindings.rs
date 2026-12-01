// SPDX-License-Identifier: AGPL-3.0-or-later

wasmtime::component::bindgen!({
    path: "extensions/wit",
    inline: "
        package tinystream:server;

        world server {
            import tinystream:ext/log@0.1.0;
            import tinystream:ext/server@0.1.0;
            import tinystream:ext/timers@0.1.0;
            import tinystream:ext/http@0.1.0;
            import tinystream:ext/websocket@0.1.0;
            import tinystream:ext/store@0.1.0;
            import tinystream:ext/library@0.1.0;
            import tinystream:ext/users@0.1.0;
            export tinystream:ext/lifecycle@0.1.0;
            export tinystream:ext/timer-handler@0.1.0;
            export tinystream:ext/websocket-handler@0.1.0;
        }
    ",
    world: "tinystream:server/server",
});
