const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("api", {
  fetchURL: (url, headers, noDefaultUA) => ipcRenderer.invoke("fetch-url", url, headers, noDefaultUA),
  openFile: () => ipcRenderer.invoke("open-file"),
});
