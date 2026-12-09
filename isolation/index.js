// Tauri isolation hook: every message from the UI to the app passes through here,
// in a sandboxed frame the UI's scripts can't reach.
// Step 0 passes messages through unchanged. From step 1, commands are validated here.
window.__TAURI_ISOLATION_HOOK__ = (payload) => payload;
