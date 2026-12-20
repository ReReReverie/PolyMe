import { invoke } from "@tauri-apps/api/core";
import "./style.css";

const preview = document.querySelector<HTMLImageElement>("#preview")!;
const button = document.querySelector<HTMLButtonElement>("#export")!;
const status = document.querySelector<HTMLElement>("#status")!;

invoke<string>("fixture_preview").then((data) => {
  preview.src = data;
}).catch((error: unknown) => {
  status.textContent = String(error);
  button.disabled = true;
});

button.addEventListener("click", async () => {
  button.disabled = true;
  status.textContent = "Choose an export location.";
  try {
    const path = await invoke<string | null>("export_fixture");
    status.textContent = path ? `Exported to ${path}` : "Export canceled.";
  } catch (error: unknown) {
    status.textContent = String(error);
  } finally {
    button.disabled = false;
  }
});
