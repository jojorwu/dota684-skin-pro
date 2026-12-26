"""Логика приложения SkinChanger: данные, списки, apply/remove/reset, превью."""
import os
import queue
import subprocess
import sys
import tempfile
import threading
import tkinter as tk
from tkinter import filedialog

from PIL import Image, ImageTk

import binding
import settings as _settings
from widgets import (
    CANVAS, DIM, F_DISPLAY, F_MONO, F_SMALL, F_TITLE, F_UI, F_UI_BIG, FAINT, GOLD, GREEN,
    HAIRLINE, MUTED, PAD, PREVIEW_BG, PREVIEW_TEXT, RED, ROW_H, SURFACE, STRONG,
    TEXT, Button, Modal, RowList, SearchField, StatusDot, _strip_slot, _t,
    plural_files,
)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREVIEW_EXE = os.path.join(ROOT, "target", "release", "preview.exe")

if getattr(sys, "frozen", False):
    CFG_FILE = os.path.join(os.path.dirname(sys.executable), "dota_path.txt")
else:
    CFG_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dota_path.txt")


class DotaSkinChangerApp:
    def __init__(self, root):
        self.root = root
        self.root.title("Dota 6.84 SkinChanger")
        w, h = 1240, 780
        sw, sh = root.winfo_screenwidth(), root.winfo_screenheight()
        w = min(w, max(1040, sw - 80))
        h = min(h, max(680, sh - 100))
        x, y = max(0, (sw - w) // 2), max(0, (sh - h) // 2)
        self.root.geometry(f"{w}x{h}+{x}+{y}")
        self.root.minsize(1040, 680)
        self.root.configure(bg=CANVAS)

        self.dota_dir = self._load_saved_path()
        self.all_heroes = []
        self.current_hero = None
        self.current_targets = {}
        self.all_cosmetics = {}
        self.busy = False
        self._queue = queue.Queue()
        self._stage_state = ("text", _t("pick_hero_preview"))
        self._stage_photo = None
        self._preview_cache = {}
        self._preview_gen = 0

        self._build()
        self.root.after(120, self._poll)
        self.load_database()

    # ---------- данные ----------

    def _load_saved_path(self):
        if os.path.exists(CFG_FILE):
            try:
                saved = open(CFG_FILE, "r", encoding="utf-8").read().strip()
                if saved:
                    return saved
            except Exception:
                pass
        return DEFAULT_DOTA_DIR

    def load_database(self):
        if self.busy:
            return
        self.busy = True
        self.apply_button.set_enabled(False)
        self.dot.set(GOLD)
        self._status(_t("db_loading"))
        threading.Thread(target=self._worker_load, daemon=True).start()

    def _worker_load(self):
        try:
            self._queue.put(("loaded", binding.load_database(self.dota_dir)))
        except Exception as err:
            self._queue.put(("error", str(err)))

    def _poll(self):
        try:
            while True:
                kind, payload = self._queue.get_nowait()
                if kind == "loaded":
                    self._on_loaded(payload)
                elif kind == "preview":
                    self._on_preview(payload)
                elif kind == "preview_err":
                    gen, message = payload
                    if gen == self._preview_gen:
                        self._stage_text(str(message))
                else:
                    self._on_error(payload)
        except queue.Empty:
            pass
        self.root.after(120, self._poll)

    def _on_loaded(self, info):
        self.busy = False
        self.all_heroes = binding.get_heroes()
        self.current_hero = None
        self.current_targets = {}
        self.all_cosmetics = {}
        self._preview_cache.clear()
        self._preview_gen += 1
        self.hero_title.configure(text=_t("select_hero"))
        self.target_list.set_items([])
        self.skin_list.set_items([])
        self.hero_search.set_count("")
        self.skin_search.set_count("")
        self._stage_text(_t("pick_hero_preview"))
        self._filter_heroes()
        self.meta_label.configure(
            text=f"{_t('heroes_count').format(n=info['heroes'])} · "
                 f"{_t('files_vpk').format(n=info['vpk_files'])}"
        )
        self.apply_button.set_enabled(True)
        self.dot.set(GREEN)
        self._status(_t("db_loaded"))
        self._refresh_mods()

    def _on_error(self, message):
        self.busy = False
        self.apply_button.set_enabled(False)
        self.dot.set(RED)
        self.meta_label.configure(text=_t("db_idle"))
        self._status(message, error=True)

    def _refresh_mods(self):
        try:
            mods = binding.list_mods()
        except Exception:
            mods = []
        self.mod_list.set_items(
            [{"title": m["title"], "meta": f"{m['files']} {plural_files(m['files'])}"} for m in mods]
        )
        total = sum(m["files"] for m in mods)
        self.mods_meta.configure(
            text=f"{len(mods)} · {total} {plural_files(total)}" if mods else _t("empty")
        )

    # ---------- 3D-превью ----------

    def _stage_text(self, text):
        self._stage_state = ("text", text)
        self._redraw_stage()

    def _redraw_stage(self):
        self.stage.delete("all")
        w = int(self.stage.winfo_width())
        h = int(self.stage.winfo_height())
        if w < 8 or h < 8:
            return
        kind, payload = self._stage_state
        if kind == "text":
            self.stage.create_text(
                w / 2, h / 2, text=payload, fill=PREVIEW_TEXT, font=F_UI,
                anchor="center", justify="center", width=w - 32,
            )
            return
        try:
            im = Image.open(payload).convert("RGBA")
        except Exception:
            self._stage_text(_t("preview_failed"))
            return
        scale = min(w / im.width, h / im.height)
        nw, nh = max(1, int(im.width * scale)), max(1, int(im.height * scale))
        if (nw, nh) != im.size:
            im = im.resize((nw, nh), Image.LANCZOS)
        self._stage_photo = ImageTk.PhotoImage(im)
        self.stage.create_image(w / 2, h / 2, image=self._stage_photo, anchor="center")

    def _request_preview(self, hero, source_id="", target_id=""):
        self._preview_gen += 1
        gen = self._preview_gen
        key = (hero, source_id, target_id)
        cached = self._preview_cache.get(key)
        if cached and os.path.exists(cached):
            self._stage_state = ("image", cached)
            self._redraw_stage()
            return
        self._stage_text(_t("rendering"))
        if not os.path.exists(PREVIEW_EXE):
            self._stage_text(_t("preview_missing"))
            return
        threading.Thread(
            target=self._worker_preview, args=(gen, key, hero, source_id, target_id), daemon=True
        ).start()

    def _preview_cmd(self, info, extra):
        cmd = [PREVIEW_EXE, "--dota", self.dota_dir, "--model", info["model"]]
        for part in info.get("parts", []):
            cmd += ["--part", part]
        for item in info.get("exclude", []):
            cmd += ["--exclude", item]
        return cmd + list(extra)

    def _worker_preview(self, gen, key, hero, source_id, target_id):
        try:
            info = binding.get_preview(hero, source_id, target_id)
            out = os.path.join(tempfile.gettempdir(), f"skin_preview_{abs(hash(key))}_{gen}.png")
            subprocess.run(
                self._preview_cmd(info, ["--out", out, "--size", "400", "--full"]),
                capture_output=True, timeout=60,
            )
            if os.path.exists(out) and os.path.getsize(out) > 0:
                self._preview_cache[key] = out
                self._queue.put(("preview", (gen, key, out)))
            else:
                self._queue.put(("preview_err", (gen, _t("preview_failed"))))
        except Exception as err:
            self._queue.put(("preview_err", (gen, str(err))))

    def _open_settings(self):
        win = tk.Toplevel(self.root)
        win.title(_t("settings"))
        win.configure(bg=SURFACE)
        win.resizable(False, False)
        try:
            win.transient(self.root)
            win.grab_set()
        except tk.TclError:
            pass

        def option(row, label, var, values):
            tk.Label(win, text=label, bg=SURFACE, fg=TEXT, font=F_UI).grid(
                row=row, column=0, padx=(20, 12), pady=(16 if row == 0 else 8, 8), sticky="w"
            )
            menu = tk.OptionMenu(win, var, *values)
            menu.configure(
                bg=INTERACTIVE, fg=TEXT, activebackground=RAISED, activeforeground=STRONG,
                highlightthickness=0, bd=0, font=F_UI, padx=8, pady=4, width=8, anchor="w",
            )
            menu["menu"].configure(bg=SURFACE, fg=TEXT, activebackground=RAISED, activeforeground=STRONG, font=F_UI)
            menu.grid(row=row, column=1, padx=(0, 20), pady=(16 if row == 0 else 8, 8), sticky="w")

        lang_cb = tk.StringVar(value=_CFG["lang"])
        option(0, _t("language"), lang_cb, ("ru", "en"))
        theme_cb = tk.StringVar(value=_CFG["theme"])
        option(1, _t("theme"), theme_cb, ("light", "dark"))
        tk.Label(win, text=_t("restart_note"), bg=SURFACE, fg=DIM, font=F_SMALL).grid(
            row=2, column=0, columnspan=2, padx=20, pady=(0, 12), sticky="w"
        )

        def ok():
            _settings.save({"lang": lang_cb.get(), "theme": theme_cb.get()})
            win.destroy()
            # Перезапускаем процесс, чтобы тема/язык применились сразу.
            try:
                subprocess.Popen([sys.executable, os.path.abspath(__file__)])
            except OSError as err:
                Modal(self.root, _t("settings"), [str(err)],
                      [(_t("got_it"), "primary", None)]).ask()
                return
            self.root.destroy()

        btn_row = tk.Frame(win, bg=SURFACE)
        btn_row.grid(row=3, column=0, columnspan=2, padx=20, pady=(0, 16), sticky="e")
        Button(btn_row, _t("ok"), kind="primary", command=ok).pack(side="left")

    def _selected_ids(self):
        target = self.target_list.current()
        skin = self.skin_list.current()
        return (skin["id"] if skin else "", target["id"] if target else "")

    def _open_3d(self):
        """Интерактивное 3D-окно текущего героя (вращение мышью, колесо — зум)."""
        if not os.path.exists(PREVIEW_EXE):
            Modal(self.root, _t("preview"), [_t("preview_missing")],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        hero = getattr(self, "current_hero", "")
        if not hero:
            Modal(self.root, _t("preview"), [_t("no_hero_first")],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        source_id, target_id = self._selected_ids()
        try:
            info = binding.get_preview(hero, source_id, target_id)
        except Exception as err:
            Modal(self.root, _t("preview"), [str(err)], [(_t("got_it"), "primary", None)]).ask()
            return
        try:
            subprocess.Popen(self._preview_cmd(info, ["--size", "720", "--full", "--interactive"]))
        except OSError as err:
            Modal(self.root, _t("preview"), [str(err)], [(_t("got_it"), "primary", None)]).ask()

    def _on_preview(self, payload):
        gen, key, out = payload
        if gen != self._preview_gen:
            return  # устаревший рендер
        self._stage_state = ("image", out)
        self._redraw_stage()

    # ---------- сборка интерфейса ----------

    def _build(self):
        header = tk.Frame(self.root, bg=SURFACE, height=56)
        header.pack(fill="x")
        header.pack_propagate(False)
        tk.Label(header, text="◆", bg=SURFACE, fg=GOLD, font=("Georgia", 13)).pack(side="left", padx=(PAD, 8))
        tk.Label(header, text="Dota 6.84 SkinChanger", bg=SURFACE, fg=STRONG, font=F_TITLE).pack(side="left")

        self.path_button = Button(header, _t("client_dir"), kind="ghost", command=self.choose_dota_dir, compact=True)
        self.path_button.pack(side="right", padx=(8, PAD))
        self.path_label = tk.Label(header, text=self.dota_dir, bg=SURFACE, fg=DIM, font=F_MONO)
        self.path_label.pack(side="right", padx=(0, 12))
        Button(header, _t("settings"), kind="ghost", command=self._open_settings, compact=True).pack(
            side="right", padx=(0, 12)
        )

        tk.Frame(self.root, bg=HAIRLINE, height=1).pack(fill="x")

        body = tk.Frame(self.root, bg=CANVAS)
        body.pack(fill="both", expand=True)

        left = tk.Frame(body, bg=CANVAS, width=280)
        left.pack(side="left", fill="y")
        left.pack_propagate(False)
        tk.Label(left, text=_t("hero"), bg=CANVAS, fg=MUTED, font=F_UI).pack(anchor="w", padx=PAD, pady=(16, 8))
        self.hero_search = SearchField(left, _t("hero_search"), on_change=self._filter_heroes)
        self.hero_search.pack(fill="x", padx=PAD)
        self.hero_list = RowList(left, on_pick=self.on_hero_selected, empty_text=_t("no_heroes"))
        self.hero_list.pack(fill="both", expand=True, pady=(12, 8))

        tk.Frame(body, bg=HAIRLINE, width=1).pack(side="left", fill="y")

        center = tk.Frame(body, bg=CANVAS)
        center.pack(side="left", fill="both", expand=True)
        center.grid_columnconfigure(0, weight=1)
        center.grid_rowconfigure(2, weight=2, minsize=120)
        center.grid_rowconfigure(5, weight=3, minsize=160)

        head = tk.Frame(center, bg=CANVAS)
        head.grid(row=0, column=0, sticky="ew", padx=PAD, pady=(16, 12))
        self.hero_title = tk.Label(head, text=_t("select_hero"), bg=CANVAS, fg=STRONG, font=F_DISPLAY, anchor="w")
        self.hero_title.pack(anchor="w")
        self.meta_label = tk.Label(head, text=_t("db_idle"), bg=CANVAS, fg=DIM, font=F_SMALL, anchor="w")
        self.meta_label.pack(anchor="w", pady=(4, 0))

        tk.Label(center, text=_t("replace"), bg=CANVAS, fg=MUTED, font=F_UI).grid(
            row=1, column=0, sticky="w", padx=PAD
        )
        self.target_list = RowList(center, on_pick=self.on_target_selected, empty_text=_t("select_hero_left"))
        self.target_list.grid(row=2, column=0, sticky="nsew", pady=(8, 12))

        tk.Frame(center, bg=HAIRLINE, height=1).grid(row=3, column=0, sticky="ew", padx=PAD)

        skin_head = tk.Frame(center, bg=CANVAS)
        skin_head.grid(row=4, column=0, sticky="ew", padx=PAD, pady=(12, 8))
        tk.Label(skin_head, text=_t("skin"), bg=CANVAS, fg=MUTED, font=F_UI).pack(side="left")
        self.skin_search = SearchField(skin_head, _t("skin_search"), on_change=self._filter_skins)
        self.skin_search.pack(side="right", fill="x", expand=True, padx=(16, 0))

        self.skin_list = RowList(center, on_pick=self.on_skin_selected, empty_text=_t("select_item_first"))
        self.skin_list.grid(row=5, column=0, sticky="nsew", pady=(0, 8))

        tk.Frame(body, bg=HAIRLINE, width=1).pack(side="right", fill="y")
        right = tk.Frame(body, bg=SURFACE, width=340)
        right.pack(side="right", fill="y")
        right.pack_propagate(False)

        preview_head = tk.Frame(right, bg=SURFACE)
        preview_head.pack(fill="x", padx=PAD, pady=(16, 8))
        tk.Label(preview_head, text=_t("preview"), bg=SURFACE, fg=MUTED, font=F_UI).pack(side="left")
        Button(preview_head, _t("open_3d"), kind="ghost", command=self._open_3d, compact=True).pack(side="right")

        self.stage = tk.Canvas(
            right, bg=PREVIEW_BG, height=296, highlightthickness=1, highlightbackground=HAIRLINE, bd=0,
        )
        self.stage.pack(fill="x", padx=PAD)
        self.stage.bind("<Configure>", lambda e: self._redraw_stage())
        self.preview_img = None

        mods_head = tk.Frame(right, bg=SURFACE)
        mods_head.pack(fill="x", padx=PAD, pady=(16, 8))
        tk.Label(mods_head, text=_t("installed_mods"), bg=SURFACE, fg=MUTED, font=F_UI).pack(side="left")
        self.mods_meta = tk.Label(mods_head, text="", bg=SURFACE, fg=FAINT, font=F_MONO)
        self.mods_meta.pack(side="right")
        self.mod_list = RowList(
            right, on_pick=lambda item, i: None, empty_text=_t("no_mods"), bg=SURFACE,
        )
        self.mod_list.pack(fill="both", expand=True)

        actions = tk.Frame(right, bg=SURFACE)
        actions.pack(fill="x", padx=PAD, pady=(8, 16))
        actions.grid_columnconfigure(0, weight=1, uniform="act")
        actions.grid_columnconfigure(1, weight=1, uniform="act")
        Button(actions, _t("remove_selected"), kind="ghost", compact=True,
               command=self.remove_selected_skin).grid(row=0, column=0, sticky="ew", padx=(0, 4))
        Button(actions, _t("reset_all"), kind="danger", compact=True,
               command=self.reset_all_skins).grid(row=0, column=1, sticky="ew", padx=(4, 0))

        tk.Frame(self.root, bg=HAIRLINE, height=1).pack(fill="x")
        footer = tk.Frame(self.root, bg=SURFACE, height=52)
        footer.pack(fill="x")
        footer.pack_propagate(False)
        self.dot = StatusDot(footer, DIM)
        self.dot.pack(side="left", padx=(PAD, 8))
        self.status_label = tk.Label(footer, text=_t("ready"), bg=SURFACE, fg=MUTED, font=F_SMALL)
        self.status_label.pack(side="left")
        tk.Label(footer, text=_t("enter_apply"), bg=SURFACE, fg=FAINT, font=F_SMALL).pack(
            side="right", padx=(0, 12)
        )
        self.apply_button = Button(footer, _t("apply"), kind="primary", command=self.apply_skin)
        self.apply_button.pack(side="right", padx=(0, PAD))

        self.root.bind("<Return>", lambda e: self.apply_skin())
        self.root.bind("<Escape>", lambda e: None)

    def _status(self, text, error=False):
        self.status_label.configure(text=text, fg=RED if error else MUTED)

    # ---------- действия ----------

    def choose_dota_dir(self):
        selected = filedialog.askdirectory(title=_t("choose_dir_title"))
        if not selected:
            return
        if not os.path.exists(os.path.join(selected, "pak01_dir.vpk")):
            Modal(self.root, _t("wrong_dir"),
                  [_t("no_vpk"), _t("need_dota_subdir")],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        self.dota_dir = os.path.normpath(selected)
        with open(CFG_FILE, "w", encoding="utf-8") as f:
            f.write(self.dota_dir)
        self.path_label.configure(text=self.dota_dir)
        self.load_database()

    def _filter_heroes(self):
        query = self.hero_search.get().lower()
        names = [n for n in self.all_heroes if query in n.lower()]
        self.hero_list.set_items([{"title": n, "meta": ""} for n in names])
        self.hero_search.set_count(f"{len(names)}/{len(self.all_heroes)}")

    def on_hero_selected(self, item, _index=None):
        try:
            info = binding.get_hero_info(item["title"])
        except Exception as err:
            Modal(self.root, _t("hero_failed"), [str(err)],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        self.current_hero = item["title"]
        self.hero_title.configure(text=self.current_hero)
        self.current_targets = {t["id"]: t for t in info["targets"]}
        self.all_cosmetics = {c["id"]: c for c in info["cosmetics"]}
        self._request_preview(item["title"], "", "")

        self.target_list.set_items([
            {
                "title": _strip_slot(t["label"].split(") ", 1)[-1]),
                "tag": _t("tag_base") if t["prefab"] == "default_item" else _t("tag_skin"),
                "meta": t["slot"],
                "id": t["id"],
            }
            for t in info["targets"]
        ])
        self._filter_skins()

    def on_target_selected(self, item, _index=None):
        self._filter_skins(slot=self.current_targets[item["id"]]["slot"])
        if self.current_hero:
            self._request_preview(self.current_hero, "", "")

    def on_skin_selected(self, item, _index=None):
        if self.current_hero:
            target = self.target_list.current()
            self._request_preview(
                self.current_hero, item["id"], target["id"] if target else ""
            )

    def _filter_skins(self, slot=None):
        if slot is None:
            target = self.target_list.current()
            slot = self.current_targets[target["id"]]["slot"] if target else None
        query = self.skin_search.get().lower()
        items = []
        for cid, cosmetic in self.all_cosmetics.items():
            if slot and cosmetic["slot"] != slot:
                continue
            if query and query not in cosmetic["label"].lower():
                continue
            items.append({"title": _strip_slot(cosmetic["label"]), "meta": cosmetic["slot"], "id": cid})
        self.skin_list.set_items(items)
        self.skin_search.set_count(str(len(items)))

    def apply_skin(self):
        hero, target, skin = self.hero_list.current(), self.target_list.current(), self.skin_list.current()
        if not (hero and target and skin):
            self.dot.set(GOLD)
            self._status(_t("pick_all"), error=True)
            return
        try:
            result = binding.apply_skin(hero["title"], target["id"], skin["id"])
        except Exception as err:
            Modal(self.root, _t("apply_failed"), [str(err)],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(_t("applied_fmt").format(title=result["title"]))
        self._preview_cache.clear()
        if self.current_hero:
            self._request_preview(self.current_hero, skin["id"], target["id"])
        Modal(
            self.root, _t("skin_applied"),
            [result["title"], _t("apply_stats").format(
                models=result["models"], pcf=result["pcf"],
                icons=result["icons"], sounds=result["sounds"])],
            [(_t("good"), "primary", None)],
        ).ask()

    def remove_selected_skin(self):
        mod = self.mod_list.current()
        if not mod:
            self._status(_t("pick_mod"), error=True)
            return
        index = self.mod_list.selected
        answer = Modal(
            self.root, _t("confirm_delete_title"),
            [mod["title"], _t("confirm_delete_body").format(meta=mod["meta"])],
            [(_t("cancel"), "ghost", False), (_t("delete_btn"), "danger", True)],
        ).ask()
        if answer is not True:
            return
        try:
            result = binding.remove_mod(index)
        except Exception as err:
            Modal(self.root, _t("mod_not_deleted"), [str(err)],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(_t("mod_deleted_fmt").format(n=result["deleted"]))
        self._preview_cache.clear()
        if self.current_hero:
            self._request_preview(self.current_hero, "", "")

    def reset_all_skins(self):
        try:
            mods = binding.list_mods()
        except Exception:
            mods = []
        total = sum(m["files"] for m in mods)
        if total == 0:
            self._status(_t("no_mods_to_reset"), error=True)
            return
        answer = Modal(
            self.root, _t("reset_all"),
            [_t("reset_confirm_body").format(count=total, files=plural_files(total))],
            [(_t("cancel"), "ghost", False), (_t("reset_btn"), "danger", True)],
        ).ask()
        if answer is not True:
            return
        try:
            result = binding.reset_all()
        except Exception as err:
            Modal(self.root, _t("reset_failed"), [str(err)],
                  [(_t("got_it"), "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(_t("files_cleared_fmt").format(n=result["deleted"]))
        self._preview_cache.clear()
        if self.current_hero:
            self._request_preview(self.current_hero, "", "")


