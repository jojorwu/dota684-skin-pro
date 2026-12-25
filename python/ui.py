"""Dota 6.84 SkinChanger — нативный интерфейс на tkinter поверх Rust-ядра dota_core.

Дизайн: тёмная панель в духе лаунчера DotaClassic — каменный графит, золото
и киноварь, Georgia как дисплейный шрифт, моно для чисел и слотов.
"""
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

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PREVIEW_EXE = os.path.join(ROOT, "target", "release", "preview.exe")

if getattr(sys, "frozen", False):
    CFG_FILE = os.path.join(os.path.dirname(sys.executable), "dota_path.txt")
else:
    CFG_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dota_path.txt")

# PID-файл: чтобы stop.py убивал ровно этот процесс, а не все python-процессы.
PID_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), ".ui.pid")

DEFAULT_DOTA_DIR = r"D:\Dota 6.84\dota"


def _write_pid():
    try:
        with open(PID_FILE, "w", encoding="utf-8") as f:
            f.write(str(os.getpid()))
    except OSError:
        pass


def _clear_pid():
    try:
        if os.path.exists(PID_FILE):
            os.remove(PID_FILE)
    except OSError:
        pass

# Тема и язык из settings.json.
import settings as _settings
_CFG = _settings.load()
_t = _settings.make_t(_CFG["lang"])
_TH = _settings.theme(_CFG["theme"])
CANVAS = _TH["CANVAS"]
SURFACE = _TH["SURFACE"]
RAISED = _TH["RAISED"]
INTERACTIVE = _TH["INTERACTIVE"]
HOVER = _TH["HOVER"]
HAIRLINE = _TH["HAIRLINE"]
TEXT = _TH["TEXT"]
STRONG = _TH["STRONG"]
MUTED = _TH["MUTED"]
DIM = _TH["DIM"]
FAINT = _TH["FAINT"]
GOLD = _TH["GOLD"]
GOLD_HOVER = _TH["GOLD_HOVER"]
RED = _TH["RED"]
RED_SOFT = _TH["RED_SOFT"]
GREEN = _TH["GREEN"]
ON_ACCENT = _TH["ON_ACCENT"]

ROW_H = 34
PAD = 16

F_DISPLAY = ("Georgia", 19)
F_TITLE = ("Georgia", 13)
F_UI = ("Segoe UI", 10)
F_UI_BIG = ("Segoe UI", 11)
F_MONO = ("Consolas", 9)
F_SMALL = ("Segoe UI", 9)


def _strip_slot(label):
    """Слот уже выведен в моно-колонку справа, из заголовка его убираем."""
    head = label.split(" [")[0]
    return head.strip() or label


def plural_files(n):
    if n % 10 == 1 and n % 100 != 11:
        return "файл"
    if 2 <= n % 10 <= 4 and not 12 <= n % 100 <= 14:
        return "файла"
    return "файлов"


class Button(tk.Label):
    """Плоская кнопка: primary — золото, ghost — нейтральная, danger — киноварь."""

    def __init__(self, parent, text, kind="ghost", command=None, fill=None):
        palette = {
            "primary": (GOLD, ON_ACCENT, GOLD_HOVER),
            "ghost": (INTERACTIVE, TEXT, "#2d3842"),
            "danger": (SURFACE, RED, RED_SOFT),
        }
        bg, fg, hover_bg = palette[kind]
        super().__init__(
            parent, text=text, bg=bg, fg=fg, cursor="hand2",
            font=F_UI_BIG if kind == "primary" else F_UI,
            anchor="center", padx=18, pady=9,
        )
        self._bg, self._fg, self._hover_bg, self._kind = bg, fg, hover_bg, kind
        self._command = command
        self.bind("<Button-1>", lambda e: self._command() if self._command else None)
        self.bind("<Enter>", lambda e: self.configure(bg=self._hover_bg))
        self.bind("<Leave>", lambda e: self.configure(bg=self._bg))
        if fill:
            self.pack(fill=fill)

    def set_enabled(self, enabled):
        self.configure(fg=self._fg if enabled else FAINT)


class RowList(tk.Frame):
    """Список строк собственной отрисовки: наведение, выбор, золотая линия слева."""

    def __init__(self, parent, on_pick=None, empty_text=""):
        super().__init__(parent, bg=CANVAS)
        self.on_pick = on_pick
        self.empty_text = empty_text
        self.items = []
        self.rows = []
        self.selected = -1

        self.canvas = tk.Canvas(self, bg=CANVAS, highlightthickness=0, bd=0)
        self.inner = tk.Frame(self.canvas, bg=CANVAS)
        self._win = self.canvas.create_window(0, 0, window=self.inner, anchor="nw")
        self.canvas.pack(side="left", fill="both", expand=True)

        self._empty = None
        self.canvas.bind("<Configure>", lambda e: self.canvas.itemconfigure(self._win, width=e.width))
        self.inner.bind("<Configure>", lambda e: self.canvas.configure(scrollregion=self.canvas.bbox("all")))
        for widget in (self.canvas, self.inner):
            widget.bind("<MouseWheel>", self._wheel)

    def _wheel(self, event):
        first, last = self.canvas.yview()
        step = -0.07 if event.delta > 0 else 0.07
        self.canvas.yview_moveto(max(0.0, min(1.0, first + step)))

    def _set_empty(self, text):
        if text:
            self._empty = tk.Label(self.inner, text=text, bg=CANVAS, fg=FAINT, font=F_SMALL, anchor="w")
            self._empty.pack(fill="x", padx=PAD, pady=12)
        elif self._empty is not None:
            self._empty.destroy()
            self._empty = None

    def set_items(self, items):
        for row in self.rows:
            row["frame"].destroy()
        self.rows = []
        self.items = list(items)
        self.selected = -1
        self.canvas.yview_moveto(0)
        self._set_empty(self.empty_text if not self.items else "")
        for index, item in enumerate(self.items):
            self.rows.append(self._make_row(index, item))

    def _make_row(self, index, item):
        frame = tk.Frame(self.inner, bg=CANVAS, height=ROW_H)
        frame.pack(fill="x")
        frame.pack_propagate(False)

        bar = tk.Frame(frame, bg=CANVAS, width=2)
        bar.pack(side="left", fill="y")

        tag = item.get("tag")
        tag_label = None
        if tag:
            tag_label = tk.Label(frame, text=tag, bg=CANVAS, fg=DIM, font=F_MONO, width=4, anchor="w")
            tag_label.pack(side="left", padx=(PAD - 2, 0))

        meta_label = None
        if item.get("meta"):
            meta_label = tk.Label(frame, text=item["meta"], bg=CANVAS, fg=FAINT, font=F_MONO, anchor="e")
            meta_label.pack(side="right", padx=(0, PAD))

        title_label = tk.Label(
            frame, text=item["title"], bg=CANVAS, fg=TEXT, font=F_UI, anchor="w",
        )
        title_label.pack(side="left", fill="x", expand=True, padx=(0 if tag else PAD, 8))

        parts = [frame, bar, title_label]
        if tag_label:
            parts.append(tag_label)
        if meta_label:
            parts.append(meta_label)

        for widget in parts:
            widget.bind("<Button-1>", lambda e, i=index: self.pick(i))
            widget.bind("<Enter>", lambda e: self._paint_row(index, hover=True))
            widget.bind("<Leave>", lambda e: self._paint_row(index, hover=False))

        return {"frame": frame, "bar": bar, "title": title_label, "tag": tag_label, "meta": meta_label}

    def _paint_row(self, index, hover=False):
        row = self.rows[index]
        active = index == self.selected
        bg = RAISED if active else (HOVER if hover else CANVAS)
        fg = STRONG if active else TEXT
        row["frame"].configure(bg=bg)
        row["title"].configure(bg=bg, fg=fg)
        row["bar"].configure(bg=GOLD if active else CANVAS)
        for label in (row["tag"], row["meta"]):
            if label is not None:
                label.configure(bg=bg, fg=GOLD if active and label is row["tag"] else (DIM if label is row["tag"] else FAINT))

    def paint_all(self):
        for index in range(len(self.rows)):
            self._paint_row(index)

    def pick(self, index, notify=True):
        if not (0 <= index < len(self.items)):
            return
        self.selected = index
        self.paint_all()
        if notify and self.on_pick:
            self.on_pick(self.items[index], index)

    def current(self):
        if 0 <= self.selected < len(self.items):
            return self.items[self.selected]
        return None

    def move(self, delta):
        if not self.items:
            return
        index = max(0, min(len(self.items) - 1, self.selected + delta))
        self.pick(index)
        self.canvas.yview_moveto(max(0.0, min(1.0, index / max(1, len(self.items)))))


class SearchField(tk.Frame):
    """Поиск с плейсхолдером и моно-счётчиком найденного."""

    def __init__(self, parent, placeholder, on_change=None, width=None):
        super().__init__(parent, bg=SURFACE, highlightbackground=HAIRLINE, highlightthickness=1)
        self.placeholder = placeholder
        self.on_change = on_change
        self.var = tk.StringVar()
        self.entry = tk.Entry(
            self, textvariable=self.var, bg=SURFACE, fg=TEXT, insertbackground=GOLD,
            relief="flat", bd=0, font=F_UI,
        )
        self.entry.pack(side="left", fill="x", expand=True, padx=(12, 8), ipady=6)
        self.count = tk.Label(self, text="", bg=SURFACE, fg=FAINT, font=F_MONO)
        self.count.pack(side="right", padx=(0, 12))
        self.entry.bind("<KeyRelease>", self._changed)
        self.entry.bind("<FocusIn>", lambda e: self._placeholder(False))
        self.entry.bind("<FocusOut>", lambda e: self._placeholder(not self.get()))
        self._placeholder(True)

    def _placeholder(self, show):
        self.entry.configure(fg=FAINT if show else TEXT)
        self.var.set(self.placeholder if show else self.var.get())

    def get(self):
        value = self.var.get().strip()
        return "" if value == self.placeholder else value

    def _changed(self, _event):
        if self.on_change:
            self.on_change()

    def set_count(self, text):
        self.count.configure(text=text)


class StatusDot(tk.Canvas):
    def __init__(self, parent, color):
        super().__init__(parent, width=8, height=8, bg=parent["bg"], highlightthickness=0, bd=0)
        self.set(color)

    def set(self, color):
        self.delete("all")
        self.create_oval(1, 1, 7, 7, fill=color, outline="")


class Modal(tk.Toplevel):
    """Тёмный диалог вместо messagebox; возвращает значение выбранного действия."""

    def __init__(self, root, title, lines, actions):
        super().__init__(root)
        self.result = None
        self.overrideredirect(True)
        self.configure(bg=RAISED, highlightbackground=HAIRLINE, highlightthickness=1)

        tk.Label(self, text=title, bg=RAISED, fg=STRONG, font=F_TITLE, anchor="w").pack(
            fill="x", padx=20, pady=(18, 8)
        )
        for line in lines:
            tk.Label(self, text=line, bg=RAISED, fg=MUTED, font=F_UI, anchor="w", justify="left").pack(
                fill="x", padx=20
            )

        row = tk.Frame(self, bg=RAISED)
        row.pack(anchor="e", padx=20, pady=(18, 18))
        for label, kind, value in reversed(actions):
            Button(row, label, kind=kind, command=lambda v=value: self._done(v)).pack(side="left", padx=(8, 0))

        self.update_idletasks()
        width = max(self.winfo_reqwidth(), 400)
        x = root.winfo_rootx() + (root.winfo_width() - width) // 2
        y = root.winfo_rooty() + max(0, (root.winfo_height() - self.winfo_reqheight()) // 2)
        self.geometry(f"{width}x{self.winfo_reqheight()}+{x}+{y}")
        self.grab_set()
        self.bind("<Escape>", lambda e: self._done(None))

    def _done(self, value):
        self.result = value
        self.destroy()

    def ask(self):
        self.root.wait_window(self)
        return self.result


class DotaSkinChangerApp:
    def __init__(self, root):
        self.root = root
        self.root.title("Dota 6.84 SkinChanger")
        self.root.geometry("1160x720")
        self.root.minsize(1020, 640)
        self.root.configure(bg=CANVAS)

        self.dota_dir = self._load_saved_path()
        self.all_heroes = []
        self.current_hero = None
        self.current_targets = {}
        self.all_cosmetics = {}
        self.busy = False
        self._queue = queue.Queue()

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
        self._status("Загрузка базы предметов")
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
                elif kind == "preview_missing":
                    self._stage_text("preview.exe не собран\nзапусти build.bat")
                elif kind == "preview_err":
                    self._stage_text(str(payload))
                else:
                    self._on_error(payload)
        except queue.Empty:
            pass
        self.root.after(120, self._poll)

    def _on_loaded(self, info):
        self.busy = False
        self.all_heroes = binding.get_heroes()
        self._filter_heroes()
        self.meta_label.configure(text=f"{info['heroes']} героев · {info['vpk_files']} файлов в pak01_dir.vpk")
        self.apply_button.set_enabled(True)
        self.dot.set(GREEN)
        self._status("База предметов загружена")
        self._refresh_mods()

    def _on_error(self, message):
        self.busy = False
        self.apply_button.set_enabled(False)
        self.dot.set(RED)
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
        self.mods_meta.configure(text=f"{len(mods)} · {total} {plural_files(total)}" if mods else "пусто")

    # ---------- 3D-превью ----------

    def _stage_text(self, text):
        self.stage.delete("all")
        w = int(self.stage.winfo_width()) or 296
        h = int(self.stage.winfo_height()) or 240
        self.stage.create_text(w / 2, h / 2, text=text, fill=FAINT, font=F_UI, anchor="center", justify="center")

    def _request_preview(self, hero, source_id):
        key = (hero, source_id)
        cached = self._preview_cache.get(key)
        if cached and os.path.exists(cached):
            self._show_preview_png(cached, key)
            return
        self._preview_gen += 1
        gen = self._preview_gen
        self._stage_text("рендер…")
        if not os.path.exists(PREVIEW_EXE):
            self._queue.put(("preview_missing", None))
            return
        threading.Thread(target=self._worker_preview, args=(gen, key, hero, source_id), daemon=True).start()

    def _worker_preview(self, gen, key, hero, source_id):
        try:
            info = binding.get_preview(hero, source_id)
            model = info["model"]
            out = os.path.join(tempfile.gettempdir(), f"skin_preview_{abs(hash(key))}.png")
            subprocess.run(
                [PREVIEW_EXE, "--dota", self.dota_dir, "--model", model, "--out", out, "--size", "240"],
                capture_output=True, timeout=60,
            )
            if os.path.exists(out) and os.path.getsize(out) > 0:
                self._preview_cache[key] = out
                self._queue.put(("preview", (gen, key, out)))
            else:
                self._queue.put(("preview_err", f"превью не отрисовалось: {model}"))
        except Exception as err:
            self._queue.put(("preview_err", str(err)))

    def _open_settings(self):
        win = tk.Toplevel(self.root)
        win.title(_t("settings"))
        win.configure(bg=SURFACE)
        win.resizable(False, False)
        tk.Label(win, text=_t("language"), bg=SURFACE, fg=STRONG, font=F_UI).grid(row=0, column=0, padx=16, pady=(16, 4), sticky="w")
        lang_cb = tk.StringVar(value=_CFG["lang"])
        tk.OptionMenu(win, lang_cb, "ru", "en").grid(row=0, column=1, padx=16, pady=(16, 4))
        tk.Label(win, text=_t("theme"), bg=SURFACE, fg=STRONG, font=F_UI).grid(row=1, column=0, padx=16, pady=4, sticky="w")
        theme_cb = tk.StringVar(value=_CFG["theme"])
        tk.OptionMenu(win, theme_cb, "light", "dark").grid(row=1, column=1, padx=16, pady=4)
        tk.Label(win, text=_t("restart_note"), bg=SURFACE, fg=FAINT, font=F_SMALL).grid(row=2, column=0, columnspan=2, padx=16, pady=(4, 0))

        def ok():
            _settings.save({"lang": lang_cb.get(), "theme": theme_cb.get()})
            win.destroy()
            # Перезапускаем процесс, чтобы тема/язык применились сразу.
            os.execv(sys.executable, [sys.executable, os.path.abspath(__file__)])

        tk.Button(win, text=_t("ok"), command=ok, bg=GOLD, fg=ON_ACCENT).grid(row=3, column=1, padx=16, pady=12, sticky="e")

    def _open_3d(self):
        """Интерактивное 3D-окно текущего героя (вращение мышью, колесо — зум)."""
        if not os.path.exists(PREVIEW_EXE):
            messagebox.showwarning("3D", "Нет preview.exe — выполни build.bat")
            return
        hero = getattr(self, "current_hero", "")
        if not hero:
            messagebox.showinfo("3D", "Сначала выбери героя")
            return
        try:
            model = binding.get_preview(hero, "")["model"]
        except Exception as err:
            messagebox.showerror("3D", str(err))
            return
        try:
            subprocess.Popen([PREVIEW_EXE, "--dota", self.dota_dir, "--model", model,
                              "--size", "460", "--interactive"])
        except OSError as err:
            messagebox.showerror("3D", str(err))

    def _on_preview(self, payload):
        gen, key, out = payload
        if gen != self._preview_gen:
            return  # устаревший рендер
        self._show_preview_png(out, key)

    def _show_preview_png(self, out, key):
        try:
            im = Image.open(out).convert("RGBA")
        except Exception:
            self._stage_text("превью не загрузилось")
            return
        w = int(self.stage.winfo_width()) or 296
        h = int(self.stage.winfo_height()) or 240
        im = im.resize((min(w, im.width), min(h, im.height)), Image.LANCZOS)
        self.preview_img = ImageTk.PhotoImage(im)
        self.stage.delete("all")
        self.stage.create_image(w / 2, h / 2, image=self.preview_img, anchor="center")

    # ---------- сборка интерфейса ----------

    def _build(self):
        header = tk.Frame(self.root, bg=SURFACE, height=56)
        header.pack(fill="x")
        header.pack_propagate(False)
        tk.Label(header, text="◆", bg=SURFACE, fg=GOLD, font=("Georgia", 13)).pack(side="left", padx=(PAD, 8))
        tk.Label(header, text="Dota 6.84 SkinChanger", bg=SURFACE, fg=STRONG, font=F_TITLE).pack(side="left")

        self.path_button = Button(header, _t("client_dir"), kind="ghost", command=self.choose_dota_dir)
        self.path_button.pack(side="right", padx=PAD)
        self.path_label = tk.Label(header, text=self.dota_dir, bg=SURFACE, fg=FAINT, font=F_MONO)
        self.path_label.pack(side="right", padx=(0, 12))

        tk.Frame(self.root, bg=HAIRLINE, height=1).pack(fill="x")

        body = tk.Frame(self.root, bg=CANVAS)
        body.pack(fill="both", expand=True)

        left = tk.Frame(body, bg=CANVAS, width=300)
        left.pack(side="left", fill="y")
        left.pack_propagate(False)
        tk.Label(left, text=_t("hero"), bg=CANVAS, fg=MUTED, font=F_UI).pack(anchor="w", padx=PAD, pady=(16, 8))
        self.hero_search = SearchField(left, _t("hero_search"), on_change=self._filter_heroes)
        self.hero_search.pack(fill="x", padx=PAD)
        self.hero_list = RowList(left, on_pick=self.on_hero_selected, empty_text=_t("no_heroes"))
        self.hero_list.pack(fill="both", expand=True, pady=(12, 0))

        tk.Frame(body, bg=HAIRLINE, width=1).pack(side="left", fill="y")

        center = tk.Frame(body, bg=CANVAS)
        center.pack(side="left", fill="both", expand=True)
        head = tk.Frame(center, bg=CANVAS)
        head.pack(fill="x", padx=PAD, pady=(16, 14))
        self.hero_title = tk.Label(head, text=_t("select_hero"), bg=CANVAS, fg=STRONG, font=F_DISPLAY, anchor="w")
        self.hero_title.pack(anchor="w")
        self.meta_label = tk.Label(head, text="База не загружена", bg=CANVAS, fg=DIM, font=F_SMALL, anchor="w")
        self.meta_label.pack(anchor="w", pady=(2, 0))

        tk.Label(center, text=_t("replace"), bg=CANVAS, fg=MUTED, font=F_UI).pack(anchor="w", padx=PAD)
        self.target_list = RowList(center, on_pick=self.on_target_selected, empty_text=_t("select_hero_left"))
        self.target_list.pack(fill="both", expand=True, pady=(8, 16))

        tk.Frame(center, bg=HAIRLINE, height=1).pack(fill="x", padx=PAD)

        skin_head = tk.Frame(center, bg=CANVAS)
        skin_head.pack(fill="x", padx=PAD, pady=(14, 8))
        tk.Label(skin_head, text=_t("skin"), bg=CANVAS, fg=MUTED, font=F_UI).pack(side="left")
        self.skin_search = SearchField(skin_head, _t("skin_search"), on_change=self._filter_skins)
        self.skin_search.pack(side="right", fill="x", expand=True, padx=(16, 0))

        self.skin_list = RowList(center, on_pick=self.on_skin_selected, empty_text=_t("select_item_first"))
        self.skin_list.pack(fill="both", expand=True)

        right = tk.Frame(body, bg=SURFACE, width=330)
        right.pack(side="right", fill="y")
        right.pack_propagate(False)
        tk.Frame(body, bg=HAIRLINE, width=1).pack(side="right", fill="y")

        preview = tk.Frame(right, bg=SURFACE)
        preview.pack(fill="x", padx=16, pady=(16, 0))
        self.stage = tk.Canvas(preview, bg=CANVAS, height=240, highlightthickness=1, highlightbackground=HAIRLINE, bd=0)
        self.stage.pack(fill="x")
        self.preview_img = None
        self._preview_cache = {}
        self._preview_gen = 0
        self._stage_text(_t("pick_hero_preview"))

        mods_head = tk.Frame(right, bg=SURFACE)
        mods_head.pack(fill="x", padx=16, pady=(20, 8))
        tk.Label(mods_head, text=_t("installed_mods"), bg=SURFACE, fg=MUTED, font=F_UI).pack(side="left")
        self.mods_meta = tk.Label(mods_head, text="", bg=SURFACE, fg=FAINT, font=F_MONO)
        self.mods_meta.pack(side="right")
        self.mod_list = RowList(right, on_pick=lambda item, i: None, empty_text=_t("no_mods"))
        self.mod_list.pack(fill="both", expand=True, pady=(0, 12))

        actions = tk.Frame(right, bg=SURFACE)
        actions.pack(fill="x", padx=16, pady=(0, 16))
        Button(actions, "Удалить выбранный", kind="danger", command=self.remove_selected_skin).pack(fill="x", pady=(0, 8))
        Button(actions, _t("open_3d"), kind="ghost", command=self._open_3d).pack(fill="x", pady=(0, 8))
        Button(actions, _t("settings"), kind="ghost", command=self._open_settings).pack(fill="x", pady=(0, 8))
        Button(actions, _t("reset_all"), kind="danger", command=self.reset_all_skins).pack(fill="x")

        tk.Frame(self.root, bg=HAIRLINE, height=1).pack(fill="x")
        footer = tk.Frame(self.root, bg=SURFACE, height=52)
        footer.pack(fill="x")
        footer.pack_propagate(False)
        self.dot = StatusDot(footer, DIM)
        self.dot.pack(side="left", padx=(PAD, 8))
        self.status_label = tk.Label(footer, text=_t("ready"), bg=SURFACE, fg=MUTED, font=F_SMALL)
        self.status_label.pack(side="left")
        tk.Label(footer, text=_t("enter_apply"), bg=SURFACE, fg=FAINT, font=F_MONO).pack(side="right", padx=(0, 12))
        self.apply_button = Button(footer, _t("apply"), kind="primary", command=self.apply_skin)
        self.apply_button.pack(side="right", padx=(0, PAD))

        self.root.bind("<Return>", lambda e: self.apply_skin())
        self.root.bind("<Escape>", lambda e: None)

    def _status(self, text, error=False):
        self.status_label.configure(text=text, fg=RED if error else MUTED)

    # ---------- действия ----------

    def choose_dota_dir(self):
        selected = filedialog.askdirectory(title="Папка dota с pak01_dir.vpk")
        if not selected:
            return
        if not os.path.exists(os.path.join(selected, "pak01_dir.vpk")):
            Modal(self.root, "Не та папка",
                  ["Внутри нет pak01_dir.vpk.", "Нужна подпапка dota рядом с файлами клиента."],
                  [("Понятно", "primary", None)]).ask()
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
            Modal(self.root, "Герой не открылся", [str(err)], [("Понятно", "primary", None)]).ask()
            return
        self.current_hero = item["title"]
        self.hero_title.configure(text=self.current_hero)
        self.current_targets = {t["id"]: t for t in info["targets"]}
        self.all_cosmetics = {c["id"]: c for c in info["cosmetics"]}
        self._request_preview(item["title"], "")

        self.target_list.set_items([
            {
                "title": _strip_slot(t["label"].split(") ", 1)[-1]),
                "tag": "БАЗА" if t["prefab"] == "default_item" else "СКИН",
                "meta": t["slot"],
                "id": t["id"],
            }
            for t in info["targets"]
        ])
        self._filter_skins()

    def on_target_selected(self, item, _index=None):
        self._filter_skins(slot=self.current_targets[item["id"]]["slot"])

    def on_skin_selected(self, item, _index=None):
        if self.current_hero:
            self._request_preview(self.current_hero, item["id"])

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
            self._status("Выбери героя, вещь и скин", error=True)
            return
        try:
            result = binding.apply_skin(hero["title"], target["id"], skin["id"])
        except Exception as err:
            Modal(self.root, "Скин не применён", [str(err)], [("Понятно", "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(f"Применено: {result['title']}")
        self._preview_cache.clear()
        if self.current_hero:
            self._request_preview(self.current_hero, "")
        Modal(
            self.root, "Скин применён",
            [result["title"],
             f"{result['models']} моделей · {result['pcf']} pcf · "
             f"{result['icons']} иконок · {result['sounds']} звуков"],
            [("Хорошо", "primary", None)],
        ).ask()

    def remove_selected_skin(self):
        mod = self.mod_list.current()
        if not mod:
            self._status("Сначала выбери мод справа", error=True)
            return
        index = self.mod_list.selected
        answer = Modal(
            self.root, "Удалить мод",
            [mod["title"], f"{mod['meta']} — остальные моды не тронем."],
            [("Отмена", "ghost", False), ("Удалить", "danger", True)],
        ).ask()
        if answer is not True:
            return
        try:
            result = binding.remove_mod(index)
        except Exception as err:
            Modal(self.root, "Мод не удалён", [str(err)], [("Понятно", "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(f"Удалено файлов: {result['deleted']}")

    def reset_all_skins(self):
        try:
            mods = binding.list_mods()
        except Exception:
            mods = []
        total = sum(m["files"] for m in mods)
        if total == 0:
            self._status("Установленных модов нет", error=True)
            return
        answer = Modal(
            self.root, "Сбросить все скины",
            [f"Удалить {total} {plural_files(total)} и вернуть оригиналы."],
            [("Отмена", "ghost", False), ("Сбросить", "danger", True)],
        ).ask()
        if answer is not True:
            return
        try:
            result = binding.reset_all()
        except Exception as err:
            Modal(self.root, "Сброс не выполнен", [str(err)], [("Понятно", "primary", None)]).ask()
            return
        self._refresh_mods()
        self.dot.set(GREEN)
        self._status(f"Очищено файлов: {result['deleted']}")
        self._preview_cache.clear()
        if self.current_hero:
            self._request_preview(self.current_hero, "")


if __name__ == "__main__":
    _write_pid()
    root = tk.Tk()
    DotaSkinChangerApp(root)
    try:
        root.mainloop()
    finally:
        _clear_pid()