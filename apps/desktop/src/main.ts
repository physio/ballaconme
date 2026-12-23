/**
 * The entry point of the UI. For now it only shows the shell and handles full screen; the
 * screens of the game come with #52.
 */

import { getCurrentWindow } from "@tauri-apps/api/window";

import { applyFullscreen, fullscreenCommand } from "./fullscreen";
import "./styles.css";

const appWindow = getCurrentWindow();

window.addEventListener("keydown", (event) => {
  const command = fullscreenCommand(event);
  if (command) {
    event.preventDefault();
    void applyFullscreen(appWindow, command);
  }
});
