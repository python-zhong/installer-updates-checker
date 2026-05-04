const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("api", {
  fetchURL: (url, headers, noBrowserUA) => ipcRenderer.invoke("fetch-url", url, headers, noBrowserUA),
  openFile: () => ipcRenderer.invoke("open-file"),
});
