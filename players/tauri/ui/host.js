const { core, event } = window.__TAURI__;

export const call = (command, args) => core.invoke(command, args);
export const listen = (name, handler) => event.listen(name, handler);
