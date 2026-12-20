# Mac Stats

A tiny menu bar app (written in Rust) that shows your Mac's CPU temperature, overall CPU use and memory in use, like:

    48°C  23%  9.6 GB

Click it for exact figures and settings: what to show, °C or °F, memory as GB or percent, and how often it updates (1–10 seconds). Settings are remembered. It has no Dock icon and uses very little CPU or memory itself.

## Build and install (one time, about 5 minutes)

1. **Apple's Command Line Tools** (skip if you already have them). In Terminal:

       xcode-select --install

2. **Rust** (skip if you already have it). In Terminal:

       curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

   Press Enter to accept the defaults, then open a new Terminal window.

3. **Build and install Mac Stats.** In Terminal, clone the repository, go into it and run the script:

       git clone https://github.com/duncantidd/mac-stats.git
       cd mac-stats
       ./build.sh --install

   This puts **Mac Stats.app** in Applications and starts it. Look at the right-hand end of your menu bar.

## Start it automatically

System Settings → General → Login Items → click **+** under "Open at Login" → choose **Mac Stats** in Applications.

## What the numbers mean

- **Temperature**: the average of the CPU die sensors (Apple Silicon "PMU tdie" / "MTR" sensors; Intel "PECI CPU" / "CPU Proximity").
- **CPU**: the whole Mac's load across all cores since the last update.
- **Memory**: the same as Activity Monitor's "Memory Used" (app memory + wired + compressed).

## If the temperature shows "–°"

Some chips name their sensors differently. Run this and send the output to whoever is helping you:

    "/Applications/Mac Stats.app/Contents/MacOS/mac-stats" --sensors

## Quit or remove

Quit from its menu ("Quit Mac Stats"). To remove it, quit it and drag Mac Stats from Applications to the Bin.
