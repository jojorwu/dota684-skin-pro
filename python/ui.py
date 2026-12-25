"""UI Dota 6.84 SkinChanger (tkinter) поверх Rust-ядра dota_core."""
import json
import os
import sys
import tkinter as tk
from tkinter import messagebox, filedialog

import binding

if getattr(sys, "frozen", False):
    # В собранном exe конфиг храним рядом с exe, а не во временной папке.
    CFG_FILE = os.path.join(os.path.dirname(sys.executable), "dota_path.txt")
else:
    CFG_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dota_path.txt")


class AutocompleteField(tk.Frame):
    """Поле ввода с выпадающим автодополнением (как в прототипе)."""

    def __init__(self, parent, on_select_callback=None, width=80):
        super().__init__(parent)
        self.on_select_callback = on_select_callback
        self.all_items = []
        self.popup = None
        self.listbox = None

        row = tk.Frame(self)
        row.pack(fill="x")

        self.var = tk.StringVar()
        self.entry = tk.Entry(row, textvariable=self.var, font=("Segoe UI", 10))
        self.entry.pack(side="left", fill="x", expand=True, ipady=2)

        self.arrow_btn = tk.Button(row, text="▼", width=3, command=self.toggle_dropdown)
        self.arrow_btn.pack(side="right")

        self.entry.bind("<KeyRelease>", self._on_key_release)
        self.entry.bind("<Down>", self._on_arrow_down)
        self.entry.bind("<Up>", self._on_arrow_up)
        self.entry.bind("<Return>", self._on_enter)
        self.entry.bind("<Escape>", lambda e: self.hide_popup())
        self.entry.bind("<FocusOut>", self._on_focus_out)

    def set_items(self, items, clear_text=False):
        self.all_items = list(items)
        if clear_text:
            self.var.set("")
        if self.popup and self.popup.winfo_exists():
            self._update_popup(self._filter_items())

    def get(self):
        return self.var.get()

    def set(self, value):
        self.var.set(value)
        self.entry.icursor(tk.END)

    def _filter_items(self):
        query = self.var.get().strip().lower()
        if not query:
            return self.all_items
        return [item for item in self.all_items if query in item.lower()]

    def toggle_dropdown(self):
        if self.popup and self.popup.winfo_exists():
            self.hide_popup()
        else:
            self.entry.focus_set()
            self._update_popup(self._filter_items())

    def _on_key_release(self, event):
        if event.keysym in ("Up", "Down", "Left", "Right", "Return", "Escape", "Tab",
                            "Shift_L", "Shift_R", "Control_L", "Control_R"):
            return
        matches = self._filter_items()
        self._update_popup(matches)

        typed = self.var.get().strip().lower()
        exact = next((item for item in matches if item.lower() == typed), None)
        if exact and self.on_select_callback:
            self.on_select_callback(exact)

    def _update_popup(self, matches):
        if not matches:
            self.hide_popup()
            return

        if not self.popup or not self.popup.winfo_exists():
            self.popup = tk.Toplevel(self)
            self.popup.wm_overrideredirect(True)
            self.popup.attributes("-topmost", True)

            frame = tk.Frame(self.popup, bd=1, relief="solid", bg="#ffffff")
            frame.pack(fill="both", expand=True)

            sb = tk.Scrollbar(frame, orient="vertical")
            self.listbox = tk.Listbox(
                frame, yscrollcommand=sb.set, font=("Segoe UI", 9),
                activestyle="none", selectbackground="#1976d2",
                selectforeground="#ffffff", bd=0, highlightthickness=0,
            )
            sb.config(command=self.listbox.yview)
            self.listbox.pack(side="left", fill="both", expand=True)
            sb.pack(side="right", fill="y")

            self.listbox.bind("<Button-1>", self._on_listbox_click)

        self.listbox.delete(0, tk.END)
        for item in matches[:50]:
            self.listbox.insert(tk.END, item)

        x = self.entry.winfo_rootx()
        y = self.entry.winfo_rooty() + self.entry.winfo_height()
        w = self.entry.winfo_width()
        self.popup.geometry(f"{w}x120+{x}+{y}")

    def hide_popup(self):
        if self.popup and self.popup.winfo_exists():
            self.popup.destroy()
        self.popup = None
        self.listbox = None

    def _on_focus_out(self, event):
        self.after(160, self._check_focus_and_hide)

    def _check_focus_and_hide(self):
        try:
            focused = self.winfo_toplevel().focus_get()
            if focused not in (self.entry, self.listbox, self.arrow_btn):
                self.hide_popup()
        except Exception:
            self.hide_popup()

    def _on_arrow_down(self, event):
        if not self.popup or not self.popup.winfo_exists():
            self._update_popup(self._filter_items())
            self.listbox.focus_set()
            self.listbox.selection_clear(0, tk.END)
            self.listbox.selection_set(0)
            self.listbox.activate(0)

    def _on_arrow_up(self, event):
        if self.popup and self.popup.winfo_exists():
            idx = self.listbox.curselection()
            if idx:
                i = max(0, idx[0] - 1)
                self.listbox.selection_clear(0, tk.END)
                self.listbox.selection_set(i)
                self.listbox.activate(i)

    def _on_enter(self, event):
        if self.popup and self.popup.winfo_exists():
            idx = self.listbox.curselection()
            if idx:
                self._choose_value(self.listbox.get(idx[0]))

    def _on_listbox_click(self, event):
        idx = self.listbox.curselection()
        if idx:
            self._choose_value(self.listbox.get(idx[0]))

    def _choose_value(self, val):
        self.set(val)
        self.hide_popup()
        if self.on_select_callback:
            self.on_select_callback(val)


class DotaSkinChangerApp:
    def __init__(self, root):
        self.root = root
        self.root.title("Dota 6.84 SkinChanger Pro (DotaLegacy)")
        self.root.geometry("620x570")
        self.root.resizable(False, False)

        self.dota_dir = self._load_saved_path()
        self.all_heroes = []
        self.current_targets = {}   # label -> {"id", "slot"}
        self.all_cosmetics = []     # [(label, {"id", "slot"})]

        self._build_ui()
        self.root.after(100, self.load_vpk_database)

    def _load_saved_path(self):
        if os.path.exists(CFG_FILE):
            try:
                saved = open(CFG_FILE, "r", encoding="utf-8").read().strip()
                if saved:
                    return saved
            except Exception:
                pass
        return r"D:\Dota 6.84\dota"

    def _refresh_installed_listbox(self):
        self.installed_listbox.delete(0, tk.END)
        try:
            for mod in binding.list_mods():
                self.installed_listbox.insert(tk.END, f"{mod['title']}  [{mod['files']} ф.]")
        except Exception:
            pass

    def _build_ui(self):
        pad = {"fill": "x", "padx": 16, "pady": 5}

        top_frame = tk.Frame(self.root)
        top_frame.pack(fill="x", padx=16, pady=(12, 4))

        self.path_label = tk.Label(top_frame, text=f"Папка dota: {self.dota_dir}", fg="#444444", anchor="w")
        self.path_label.pack(side="left", fill="x", expand=True)

        tk.Button(top_frame, text="Выбрать папку", command=self.choose_dota_dir, width=15).pack(side="right")

        self.status_label = tk.Label(
            self.root, text="Загрузка базы предметов из pak01_dir.vpk...",
            fg="#1565c0", font=("Segoe UI", 9, "bold"),
        )
        self.status_label.pack(pady=4)

        tk.Label(self.root, text="1. Выбери героя:", font=("Segoe UI", 9, "bold")).pack(anchor="w", padx=16)
        self.hero_field = AutocompleteField(self.root, on_select_callback=self.on_hero_selected)
        self.hero_field.pack(**pad)

        tk.Label(self.root, text="2. Что заменяем (базовая вещь героя или надетый скин):",
                 font=("Segoe UI", 9, "bold")).pack(anchor="w", padx=16)
        self.target_field = AutocompleteField(self.root, on_select_callback=self.on_target_selected)
        self.target_field.pack(**pad)

        tk.Label(self.root, text="3. На какой скин заменить:", font=("Segoe UI", 9, "bold")).pack(anchor="w", padx=16)
        self.skin_field = AutocompleteField(self.root)
        self.skin_field.pack(**pad)

        tk.Label(self.root, text="4. Активные моды:", font=("Segoe UI", 9, "bold")).pack(anchor="w", padx=16, pady=(6, 0))
        list_frame = tk.Frame(self.root)
        list_frame.pack(fill="x", padx=16, pady=4)

        scrollbar = tk.Scrollbar(list_frame, orient="vertical")
        self.installed_listbox = tk.Listbox(list_frame, height=5, yscrollcommand=scrollbar.set, font=("Segoe UI", 9))
        scrollbar.config(command=self.installed_listbox.yview)
        self.installed_listbox.pack(side="left", fill="x", expand=True)
        scrollbar.pack(side="right", fill="y")

        btn_frame = tk.Frame(self.root)
        btn_frame.pack(pady=12)

        self.apply_btn = tk.Button(
            btn_frame, text="Применить скин", command=self.apply_skin,
            bg="#2e7d32", fg="white", font=("Segoe UI", 10, "bold"),
            width=19, height=2, state="disabled",
        )
        self.apply_btn.pack(side="left", padx=6)

        tk.Button(
            btn_frame, text="Удалить выбранный", command=self.remove_selected_skin,
            bg="#ef6c00", fg="white", font=("Segoe UI", 10, "bold"), width=19, height=2,
        ).pack(side="left", padx=6)

        tk.Button(
            btn_frame, text="Сбросить все скины", command=self.reset_all_skins,
            bg="#c62828", fg="white", font=("Segoe UI", 10, "bold"), width=19, height=2,
        ).pack(side="left", padx=6)

    def choose_dota_dir(self):
        selected = filedialog.askdirectory(title="Укажи папку dota (внутри которой лежит pak01_dir.vpk)")
        if not selected:
            return
        vpk_check = os.path.join(selected, "pak01_dir.vpk")
        if not os.path.exists(vpk_check):
            messagebox.showerror("Неверная папка", "В выбранной папке не найден pak01_dir.vpk! Выбери именно подпапку dota.")
            return

        self.dota_dir = os.path.normpath(selected)
        with open(CFG_FILE, "w", encoding="utf-8") as f:
            f.write(self.dota_dir)
        self.path_label.config(text=f"Папка dota: {self.dota_dir}")
        self.load_vpk_database()

    def load_vpk_database(self):
        self.status_label.config(text="Загрузка базы предметов из pak01_dir.vpk...", fg="#1565c0")
        self.root.update_idletasks()
        try:
            info = binding.load_database(self.dota_dir)
            self.all_heroes = binding.get_heroes()
            self.hero_field.set_items(self.all_heroes, clear_text=True)
            self.status_label.config(text=f"Готово! Загружено героев: {info['heroes']}", fg="#2e7d32")
            self.apply_btn.config(state="normal")
            self._refresh_installed_listbox()
        except Exception as err:
            self.status_label.config(text=str(err), fg="#c62828")
            self.apply_btn.config(state="disabled")
            messagebox.showerror("Ошибка VPK", f"Не удалось прочитать базу предметов:\n{err}")

    def on_hero_selected(self, hero):
        try:
            info = binding.get_hero_info(hero)
        except Exception as err:
            messagebox.showerror("Ошибка", str(err))
            return
        self.current_targets = {t["label"]: t for t in info["targets"]}
        self.all_cosmetics = [(c["label"], c) for c in info["cosmetics"]]

        self.target_field.set_items(list(self.current_targets.keys()), clear_text=True)
        if self.current_targets:
            first_target = next(iter(self.current_targets))
            self.target_field.set(first_target)
            self.on_target_selected(first_target)
        else:
            self.on_target_selected("")

    def on_target_selected(self, selected_target=None):
        if selected_target is None:
            selected_target = self.target_field.get()
        cur_slot = self.current_targets[selected_target]["slot"] if selected_target in self.current_targets else ""
        slot_cosmetics = [label for label, item in self.all_cosmetics if item["slot"] == cur_slot]
        self.skin_field.set_items(slot_cosmetics, clear_text=True)

    def apply_skin(self):
        t_key = self.target_field.get()
        s_key = self.skin_field.get()
        if t_key not in self.current_targets or s_key not in dict(self.all_cosmetics):
            messagebox.showwarning("Внимание", "Выбери исходный предмет и скин из списка!")
            return

        hero = self.hero_field.get()
        target = self.current_targets[t_key]
        source = dict(self.all_cosmetics)[s_key]
        try:
            result = binding.apply_skin(hero, target["id"], source["id"])
        except Exception as err:
            messagebox.showerror("Ошибка", str(err))
            return
        self._refresh_installed_listbox()
        messagebox.showinfo(
            "Успех",
            f"Скин «{result['title']}» установлен!\n"
            f"Моделей: {result['models']} | {result['pcf']} | Иконок: {result['icons']} | Звуков: {result['sounds']}",
        )

    def remove_selected_skin(self):
        selection = self.installed_listbox.curselection()
        if not selection:
            messagebox.showwarning("Внимание", "Выдели мод в списке выше, чтобы удалить только его.")
            return
        mod_title = binding.list_mods()[selection[0]]["title"]
        if not messagebox.askyesno("Удаление мода", f"Удалить выбранный мод?\n\n{mod_title}"):
            return
        try:
            result = binding.remove_mod(selection[0])
        except Exception as err:
            messagebox.showerror("Ошибка", str(err))
            return
        self._refresh_installed_listbox()
        messagebox.showinfo("Готово", f"Удалено файлов: {result['deleted']}. Остальные моды не затронуты.")

    def reset_all_skins(self):
        try:
            mods = binding.list_mods()
        except Exception:
            mods = []
        total = sum(m["files"] for m in mods)
        if total == 0:
            messagebox.showinfo("Информация", "В папке dota нет установленных модов.")
            return
        if not messagebox.askyesno("Полный сброс модов", f"Удалить ВСЕ моды и изменения (всего {total} файлов)?"):
            return
        try:
            result = binding.reset_all()
        except Exception as err:
            messagebox.showerror("Ошибка", str(err))
            return
        self._refresh_installed_listbox()
        messagebox.showinfo("Готово", f"Полная очистка завершена! Удалено файлов: {result['deleted']}.")


if __name__ == "__main__":
    app_root = tk.Tk()
    DotaSkinChangerApp(app_root)
    app_root.mainloop()
