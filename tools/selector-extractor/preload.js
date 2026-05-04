const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("api", {
  fetchURL: (url, headers) => ipcRenderer.invoke("fetch-url", url, headers),
  openFile: () => ipcRenderer.invoke("open-file"),
});
