(() => {
  "use strict";

  const platforms = document.querySelector(".platforms");
  const files = document.querySelector(".files");
  const appearance = document.querySelector(".appearance");
  const commands = document.querySelector(".popup");
  const status = document.querySelector("figcaption");
  const more = commands.querySelector('[data-command="more"] span');
  const finder = commands.querySelector('[data-command="finder"]');
  const shortcuts = commands.querySelectorAll("kbd");
  const systems = {
    windows: {
      shortcuts: ["Enter", "F2"],
      menu: "More actions…",
      description: "Windows opens its Shell menu. Hold Shift to request extra actions."
    },
    linux: {
      shortcuts: ["Enter", "F2"],
      menu: "More actions",
      description: "Linux looks up installed apps and compatible KDE services for the selection."
    },
    mac: {
      shortcuts: ["Return", "⌘ R"],
      menu: "Open with",
      description: "On macOS 12 or later, Launch Services lists apps for the selection."
    }
  };
  const actions = {
    image: ["Edit image", "Open Cover.png in your preferred image editor."],
    text: ["Edit text", "Open Notes.txt in your preferred text editor."],
    folder: ["Open in terminal", "Start your terminal in the Originals folder."]
  };
  let current = systems.windows;
  let selected = files.querySelector('[aria-pressed="true"]');
  platforms.hidden = false;
  appearance.hidden = false;
  files.addEventListener("click", event => {
    const button = event.target.closest("button");
    if (!button) return;
    selected.setAttribute("aria-pressed", "false");
    selected = button;
    selected.setAttribute("aria-pressed", "true");
    const [label, hint] = actions[selected.dataset.file];
    commands.querySelector('[data-command="custom"] span').textContent = label;
    status.textContent = "Sample rule · " + hint;
  });

  appearance.addEventListener("click", event => {
    const button = event.target.closest("button");
    if (!button) return;
    const enabled = commands.classList.toggle(button.dataset.option);
    button.setAttribute("aria-pressed", String(enabled));
  });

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
    const name = selected.textContent;
    const hints = {
      open: "Open " + name + " in the host app.",
      custom: actions[selected.dataset.file][1],
      copy: "Copy the full path of " + name + " to the clipboard.",
      rename: "Change the name of " + name + " in the host app.",
      finder: "Reveal " + name + " in the Artwork folder in Finder.",
      more: current.description
    };
    status.textContent = "Preview · " + hints[button.dataset.command];
  });
})();
