(() => {
  "use strict";

  const platforms = document.querySelector(".platforms");
  const commands = document.querySelector(".popup");
  const status = document.querySelector("figcaption");
  const more = commands.querySelector('[data-command="more"] span');
  const finder = commands.querySelector('[data-command="finder"]');
  const shortcuts = commands.querySelectorAll("kbd");
  const systems = {
    windows: {
      shortcuts: ["Enter", "Space", "F2"],
      menu: "More actions…",
      description: "Windows opens its Shell menu for ContextWiz.svg. Hold Shift to request extra actions."
    },
    linux: {
      shortcuts: ["Enter", "Space", "F2"],
      menu: "More actions",
      description: "Linux looks up installed SVG viewers and compatible KDE services for this file."
    },
    mac: {
      shortcuts: ["Return", "Space", "⌘ R"],
      menu: "Open with",
      description: "On macOS 12 or later, Launch Services lists apps that can open this SVG."
    }
  };
  const hints = {
    open: "The host app opens ContextWiz.svg in its preferred viewer.",
    preview: "The host app shows a preview of the ContextWiz mark.",
    copy: "The host app copies the full path of ContextWiz.svg to the clipboard.",
    rename: "The host app starts editing the file name and handles any naming conflicts.",
    finder: "Finder opens the Artwork folder with ContextWiz.svg selected."
  };
  let current = systems.windows;
  platforms.hidden = false;
  platforms.addEventListener("click", event => {
    const button = event.target.closest("button");
    if (!button) return;
    current = systems[button.dataset.system];
    for (const option of platforms.querySelectorAll("button")) {
      option.setAttribute("aria-pressed", String(button === option));
    }
    shortcuts.forEach((key, index) => {
      key.textContent = current.shortcuts[index];
    });
    more.textContent = current.menu;
    finder.hidden = current !== systems.mac;
    status.textContent = current.description;
  });

  commands.addEventListener("click", event => {
    const button = event.target.closest("button");
    if (!button) return;
    const command = button.dataset.command;
    status.textContent = command === "more" ? current.description : hints[command];
  });
})();
