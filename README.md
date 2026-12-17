# npc-clothing-filter
Customize NPC clothing throughout the game with configurable filters for men and women, while preserving the game's original outfit selection, character identities and variety.

NPC Clothing Filter
A lightweight, customizable clothing filter for NPCs, designed to give players more control over character appearances throughout the game while preserving its original atmosphere and variety.

Whether you're exploring the city, visiting the beach or progressing through missions, NPC Clothing Filter automatically filters outfits according to your preferences.
Features
- Automatic clothing filtering — Checks NPC outfits against your preferences.
- Separate filters for men and women — Customize exactly what's allowed.
- Natural outfit selection — Preserves the game's original clothing selection wherever possible.
- Character preservation — Keeps story characters and their identities intact.
- Existing clothing assets — Uses clothing already available in the game.
- Persistent settings — Your preferences are saved automatically.
- Manual scene cover — Temporarily hide sensitive scenes.
- Simple installation — Only one DLL required.
- No original game files modified.
Available filters
Women	Men
Tank tops	Tank tops
Cropped tops	Shorts
Shorts	Swim briefs
Bikinis and swimsuits	Underwear only
Skirts and dresses	Missing bottoms
Underwear only	
Missing top or bottom	
Unverified coverage	


Every category can be individually allowed or blocked.
How it works
Game selects an NPC and suitable outfits
                  ↓
     Check against your preferences
                  ↓
          Outfit allowed?
          ├── Yes → Keep it
          └── No
                  ↓
     Exclude unsuitable options
                  ↓
    Game selects an allowed outfit
                  ↓
             Apply outfit
When no suitable outfit is available, the mod attempts to find compatible clothing alternatives while preserving the character's identity.

The game remains responsible for its original area preferences and outfit selection wherever possible.
Installation
1. Download the Easy ZIP from Releases.
2. Extract the ZIP.
3. Open your runner's mods folder.
4. Copy protagonist-swap.dll into it.
5. Launch the game and press F5.
Runner-specific installation instructions are included in the ZIP.
Controls
Key	Action
F5	Open or close the menu
↑ ↓	Navigate
Enter	Expand or toggle an option
← →	Change an option
Pause / Break	Toggle scene cover
Ctrl + End	Alternative scene cover shortcut


Compatibility
- Windows 64-bit
- Game version 1.0.2.1
- VODKA and compatible DLL mod loaders
Known limitations
Some scripted appearances, unusual clothing combinations and pre-rendered cutscenes may bypass automatic filtering. Complete coverage cannot be guaranteed.

Additional runner testing and community feedback are welcome.
Credits
Based on the original Protagonist Swap mod, with extensive modifications to introduce automatic NPC clothing filtering and customization.

Released under GPL-3.0-or-later.
