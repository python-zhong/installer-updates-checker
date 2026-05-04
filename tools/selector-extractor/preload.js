const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("api", {
  fetchURL: (url, headers, noBrowserUA) => ipcRenderer.invoke("fetch-url", url, headers, noBrowserUA),
  openFile: () => ipcRenderer.invoke("open-file"),
  onMenuOpenFile: (cb) => ipcRenderer.on("menu-open-file", () => cb()),
  onMenuFind: (cb) => ipcRenderer.on("menu-find", () => cb()),
  onMenuFindNext: (cb) => ipcRenderer.on("menu-find-next", () => cb()),
  onMenuFindPrev: (cb) => ipcRenderer.on("menu-find-prev", () => cb()),
  onSetLang: (cb) => ipcRenderer.on("set-lang", (_e, lang) => cb(lang)),
  setLanguage: (lang) => ipcRenderer.send("set-language", lang),
});
