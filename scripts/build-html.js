const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "..");
const dir = path.join(root, "assets", "ui", "partials");
const order = [
  "head.html", "sidebar.html", "dashboard.html", "clients.html",
  "vhd.html", "personal-disk.html", "disk-mgmt.html", "settings.html", "logs-footer.html",
  "modal-client.html", "modal-disk.html", "modal-misc.html", "scripts.html"
];
const chunks = order.map((name) => {
  const p = path.join(dir, name);
  if (!fs.existsSync(p)) {
    console.error("Partial hilang: " + p);
    process.exit(1);
  }
  return fs.readFileSync(p, "utf8").replace(/\r\n/g, "\n").replace(/\n$/, "");
});
fs.writeFileSync(path.join(root, "assets", "ui", "index.html"), chunks.join("\n") + "\n");
