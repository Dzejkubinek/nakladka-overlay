<img src="assets/icon.svg" width="64" height="64" alt="">

# Nakładka

Lekka nakładka dla Windows: półprzezroczyste zdjęcie nad grą albo kalamburami, przez które da się klikać i rysować.

- jeden proces, ~8–15 MB RAM, 0% CPU w spoczynku (brak pętli renderującej)
- jeden plik `.exe` (~1,5 MB), bez instalatora i runtime'u
- brak hooków klawiatury i wstrzykiwania do gry, tylko okno „zawsze na wierzchu”

## Budowanie

```
.\build.ps1        # buduje i kładzie Nakladka.exe w głównym folderze projektu
.\build.ps1 -Run   # to samo + restart uruchomionej kopii
```

Wymaga Rusta z toolchainem MSVC. Przy pierwszym starcie (bez wybranego obrazu) pokazuje się karta z instrukcją, żeby od razu było widać, że nakładka działa.

## Użycie

Po uruchomieniu ikona pojawia się w zasobniku obok zegara. Kliknięcie otwiera menu.

| Skrót | Działanie |
|---|---|
| `Ctrl+Shift+V` | wklej obraz ze schowka |
| `Ctrl+Shift+O` | pokaż / ukryj |
| `Ctrl+Shift+E` | tryb edycji (włącz / wyłącz) |
| `Ctrl+Shift+X` | zakończ tryb edycji |
| `Ctrl+Shift+↑ / ↓` | krycie ±10% |
| `Ctrl+Shift++ / -` | powiększ / pomniejsz |
| `Ctrl+Shift+← / →` | poprzedni / następny obraz z tego samego folderu |

W trybie edycji (cyjanowa ramka) nakładkę przesuwa się myszą, kółko ją skaluje, strzałki przesuwają o 1 px (z Shift o 10 px), można też upuścić na nią plik. `Ctrl+Shift+X` (albo ponownie `Ctrl+Shift+E`) kończy edycję i oddaje fokus grze. `Esc` celowo nic nie robi, żeby przypadkowe wciśnięcie w grze nie zmieniało nakładki. Poza trybem edycji wszystkie kliknięcia przechodzą do gry.

Ustawienia zapisują się w `overlay.ini` obok `.exe`. Klucz `skroty` zmienia modyfikatory skrótów, np. `skroty=alt+shift`.

**Ograniczenie:** gra musi działać w trybie okna bez ramki („borderless”). Nad pełnym ekranem exclusive żadna nakładka się nie wyświetli.
