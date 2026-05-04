const { app, BrowserWindow, ipcMain, dialog, Menu } = require("electron");
const path = require("path");
const fs = require("fs");
const zlib = require("zlib");

let mainWindow;

function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1280,
    height: 900,
    webPreferences: {
      preload: path.join(__dirname, "preload.js"),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  mainWindow.loadFile(path.join(__dirname, "renderer", "index.html"));
}

function buildMenu(lang) {
  const isZh = lang === "zh";
  const menuTemplate = [
    {
      label: isZh ? "文件" : "File",
      submenu: [
        {
          label: isZh ? "打开文件..." : "Open File...",
          accelerator: "CmdOrCtrl+O",
          click: () => mainWindow.webContents.send("menu-open-file"),
        },
        { type: "separator" },
        {
          label: isZh ? "设置" : "Settings",
          submenu: [
            {
              label: isZh ? "语言" : "Language",
              submenu: [
                {
                  label: "中文",
                  type: "radio",
                  checked: isZh,
                  click: () => mainWindow.webContents.send("set-lang", "zh"),
                },
                {
                  label: "English",
                  type: "radio",
                  checked: !isZh,
                  click: () => mainWindow.webContents.send("set-lang", "en"),
                },
              ],
            },
          ],
        },
        { type: "separator" },
        { label: isZh ? "退出" : "Exit", role: "quit" },
      ],
    },
    {
      label: isZh ? "编辑" : "Edit",
      submenu: [
        {
          label: isZh ? "查找..." : "Find...",
          accelerator: "CmdOrCtrl+F",
          click: () => mainWindow.webContents.send("menu-find"),
        },
      ],
    },
    {
      label: isZh ? "视图" : "View",
      submenu: [
        { label: isZh ? "重新加载" : "Reload", role: "reload" },
        { label: isZh ? "开发者工具" : "Toggle Developer Tools", role: "toggleDevTools" },
      ],
    },
    {
      label: isZh ? "帮助" : "Help",
      submenu: [
        {
          label: isZh ? "关于 Selector Extractor" : "About Selector Extractor",
          click: () => {
            dialog.showMessageBox(mainWindow, {
              type: "info",
              title: isZh ? "关于" : "About",
              message: "Selector Extractor",
              detail: isZh
                ? "版本 1.0.0\n\n可视化 CSS 选择器提取工具\n兼容 Rust scraper crate"
                : "Version 1.0.0\n\nVisual CSS selector extraction tool\nCompatible with Rust scraper crate",
            });
          },
        },
      ],
    },
  ];

  const menu = Menu.buildFromTemplate(menuTemplate);
  Menu.setApplicationMenu(menu);
}

ipcMain.on("set-language", (_event, lang) => {
  buildMenu(lang !== "zh" ? "en" : "zh");
});

// Fetch raw HTML via Node.js (no JS execution).
const DEFAULT_HEADERS = {
  "User-Agent":
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
  Accept: "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
  "Accept-Encoding": "gzip, deflate, br",
};

async function fetchRawHTML(url, headers, noBrowserUA) {
  const https = url.startsWith("https") ? require("https") : require("http");
  const merged = noBrowserUA
    ? { "User-Agent": "selector-extractor/0.0.1", Accept: DEFAULT_HEADERS.Accept, "Accept-Encoding": DEFAULT_HEADERS["Accept-Encoding"] }
    : { ...DEFAULT_HEADERS };
  if (headers) Object.assign(merged, headers);
  const options = { timeout: 15000, headers: merged };
  return new Promise((resolve, reject) => {
    const req = https.get(url, options, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        req.destroy();
        resolve(fetchRawHTML(new URL(res.headers.location, url).href, headers));
        return;
      }
      const ce = res.headers["content-encoding"];
      let decompress;
      if (ce === "gzip") {
        decompress = zlib.createGunzip();
      } else if (ce === "deflate") {
        decompress = zlib.createInflate();
      } else if (ce === "br") {
        decompress = zlib.createBrotliDecompress();
      }

      let stream = res;
      if (decompress) stream = res.pipe(decompress);

      let data = "";
      stream.on("data", (chunk) => (data += chunk));
      stream.on("end", () => {
        if (res.statusCode < 200 || res.statusCode >= 300) {
          const err = new Error(`HTTP ${res.statusCode}`);
          err.body = data;
          err.statusCode = res.statusCode;
          reject(err);
        } else {
          resolve(data);
        }
      });
      if (decompress) stream.on("error", reject);
    });
    req.on("error", reject);
    req.on("timeout", () => {
      req.destroy();
      reject(new Error("Request timed out"));
    });
  });
}

ipcMain.handle("fetch-url", async (_event, url, headers, noBrowserUA) => {
  try {
    const html = await fetchRawHTML(url, headers, noBrowserUA);
    return { ok: true, html };
  } catch (e) {
    return { ok: false, error: e.message, statusCode: e.statusCode, body: e.body };
  }
});

ipcMain.handle("open-file", async () => {
  const result = await dialog.showOpenDialog(mainWindow, {
    properties: ["openFile"],
    filters: [{ name: "HTML Files", extensions: ["html", "htm"] }],
  });
  if (result.canceled || result.filePaths.length === 0) return null;
  const html = fs.readFileSync(result.filePaths[0], "utf-8");
  return { path: result.filePaths[0], html };
});

app.whenReady().then(createWindow);

app.on("window-all-closed", () => {
  if (process.platform !== "darwin") app.quit();
});
app.on("activate", () => {
  if (BrowserWindow.getAllWindows().length === 0) createWindow();
});
