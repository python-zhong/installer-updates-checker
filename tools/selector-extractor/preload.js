const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("api", {
  fetchURL: (url) => ipcRenderer.invoke("fetch-url", url),
  openFile: () => ipcRenderer.invoke("open-file"),
});
