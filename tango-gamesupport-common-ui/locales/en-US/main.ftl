play-play = Play
save-tab-cover = Cover
save-review = Review
save-tab-navicust = NaviCust
save-tab-folder = Folder
save-tab-patch-cards = Patch Cards
save-tab-auto-battle-data = Auto Battle Data
save-file = File { $num }
folder-group = Group by card
folder-group-cards = Group by card
save-copy = Copy
copied = Copied!
save-copy-image = Copy as image
save-edit = Edit
save-edit-save = Save
save-edit-cancel = Cancel
save-view-widen = Extend build view
save-view-narrow = Unextend build view
folder-edit-search = Search cards…
folder-edit-search-cards = Search cards…
folder-edit-folder = Folder
folder-edit-count = { $count } / { $limit }
folder-edit-navi = Navi { $used } / { $limit }
folder-edit-mega = Mega { $used } / { $limit }
folder-edit-giga = Giga { $used } / { $limit }
folder-edit-limits-or = or
folder-edit-copies-tip = Pro tip: Right-clicking a Standard card adds 5 copies of it
folder-edit-dark = Dark { $used } / { $limit }
folder-edit-reg-memory = Reg { $mb }MB
folder-edit-tag-memory = Tag { $mb }MB
build-chip-unknown = Card #{ $id }
build-card-unknown = Card #{ $id }
build-patch-card-unknown = Patch Card #{ $id }
build-navicust-part-unknown = NaviCust part #{ $id }
build-violation-navicust-materialization = The materialized NaviCust grid does not match its installed pieces.
build-violation-chip-illegal-for-program-deck = Not a legal program card for this deck slot.
build-violation-program-deck-exceeds-memory = The wired deck uses { $used }MB; its capacity is { $limit }MB.
build-violation-slot-in-chip-exceeds-memory = This SLOT IN card uses { $used }MB; the limit is { $limit }MB.
build-violation-program-deck-missing-navi = The program deck has no legal Navi card.
build-violation = { $subject }: { $reason }
build-violation-patch-cards-exceed-memory = Total patch card memory: { $used }MB; the limit is { $limit }MB.
build-violation-patch-card4-wrong-slot-reason = Installed in Mod Card slot { $actual_slot }; belongs in { $expected_slot }.
build-violation-patch-card4-not-in-catalog-reason = Mod Card slot { $actual_slot } is not in this game's catalog.
build-violation-folder-not-full = { $required ->
    [one] Folder contains { $used } of the required 1 card.
   *[other] Folder contains { $used } of the required { $required } cards.
}
build-violation-folder-not-full-cards = { $required ->
    [one] Folder contains { $used } of the required 1 card.
   *[other] Folder contains { $used } of the required { $required } cards.
}
build-violation-chip-illegal-for-game = Not legal for this game or version.
build-violation-chip-code-unavailable = This code is not available for this card.
build-violation-too-many-copies-of-chip = { $used ->
    [one] 1 copy is installed; the limit is { $limit }.
   *[other] { $used } copies are installed; the limit is { $limit }.
}
build-violation-too-many-navi-chips = { $used ->
    [one] The folder contains 1 Navi card; the limit is { $limit }.
   *[other] The folder contains { $used } Navi cards; the limit is { $limit }.
}
build-violation-too-many-mega-chips = { $used ->
    [one] The folder contains 1 Mega card; the limit is { $limit }.
   *[other] The folder contains { $used } Mega cards; the limit is { $limit }.
}
build-violation-too-many-giga-chips = { $used ->
    [one] The folder contains 1 Giga card; the limit is { $limit }.
   *[other] The folder contains { $used } Giga cards; the limit is { $limit }.
}
build-violation-too-many-mega-cards = { $used ->
    [one] The folder contains 1 Mega card; the limit is { $limit }.
   *[other] The folder contains { $used } Mega cards; the limit is { $limit }.
}
build-violation-too-many-giga-cards = { $used ->
    [one] The folder contains 1 Giga card; the limit is { $limit }.
   *[other] The folder contains { $used } Giga cards; the limit is { $limit }.
}
build-violation-too-many-dark-chips = { $used ->
    [one] The folder contains 1 Dark card; the limit is { $limit }.
   *[other] The folder contains { $used } Dark cards; the limit is { $limit }.
}
build-violation-regular-chip-exceeds-memory = The Regular card uses { $used }MB; the limit is { $limit }MB.
build-violation-tag-chips-exceed-memory = The Tag cards use { $used }MB; the limit is { $limit }MB.
build-violation-navicust-invalid-shape-reason = Placed on grid with invalid shape.
build-violation-patch-card-exceeds-memory-with-contribution = This patch card uses { $mb }MB; the total is { $used }MB; the limit is { $limit }MB.
folder-cannot-add-full = Cannot add: the folder is full.
folder-cannot-add-card-limit = Cannot add: the folder already contains { $current }; the limit is { $limit }.
folder-cannot-add-mega-card-limit = { $current ->
    [one] Cannot add: the folder already contains 1 Mega card; the limit is { $limit }.
   *[other] Cannot add: the folder already contains { $current } Mega cards; the limit is { $limit }.
}
folder-cannot-add-giga-card-limit = { $current ->
    [one] Cannot add: the folder already contains 1 Giga card; the limit is { $limit }.
   *[other] Cannot add: the folder already contains { $current } Giga cards; the limit is { $limit }.
}
save-edit-sort = Sort
save-edit-sort-ascending = Ascending
save-edit-sort-descending = Descending
save-edit-clear = Clear all
folder-sort-id = ID
folder-sort-name = ABCDE
folder-sort-code = Code
folder-sort-attack = Attack
folder-sort-ap = AP
folder-sort-element = Element
folder-sort-mb = MB
folder-sort-hp = HP
folder-sort-hex = Hex
folder-sort-abcd = ABCD
folder-sort-color = Color
folder-sort-number = Number
navi-base-hp = HP
navi-buster-attack = Attack
navi-buster-rapid = Rapid
navi-buster-charge = Charge
navi-edit-select = Navi
navicust-grid-size = Grid: { $cols } × { $rows }
navicust-edit-grid = NaviCust
navicust-edit-count = { $count ->
    [one] 1 part
   *[other] { $count } parts
}
navicust-edit-rotate = Rotate
navicust-edit-compress = Compress
navicust-edit-uncompress = Uncompress
navicust-edit-search = Search parts…
navicust-sort-id = ID
navicust-sort-name = ABCDE
navicust-sort-color = Color
patch-card-edit-search = Search cards…
patch-card-edit-count = { $count ->
    [one] 1 card
   *[other] { $count } cards
}
patch-card-edit-mb = { $mb }MB / { $limit }MB
patch-card-sort-id = ID
patch-card-sort-name = ABCDE
patch-card-sort-mb = MB
patch-card4-none = None
auto-battle-data-secondary-standard-chips = Standard cards (secondary)
auto-battle-data-standard-chips = Standard cards
auto-battle-data-mega-chips = Mega cards
auto-battle-data-giga-chip = Giga card
auto-battle-data-combos = Combos
auto-battle-data-program-advance = Program advance
auto-battle-data-edit-used = Used
auto-battle-data-edit-secondary = Sec.
auto-battle-data-edit-count = { $count ->
    [one] 1 card
   *[other] { $count } cards
}
save-empty = This save has no data for this view.

save-tab-program-deck = Program Deck
save-tab-party = Party
save-tab-abilities = Abilities

# Star Force: the Ability Wave. A "P value" is what an ability takes of
# the wave's capacity, Mega Man's Link Power.
ability-edit-abilities = Abilities
ability-edit-count = { $count } / { $limit }
ability-link-power = Link Power
ability-wave = { $used }p / { $capacity }p
ability-edit-search = Search abilities…
ability-sort-id = ID
ability-sort-hex = Hex
ability-sort-p-value = P Value
ability-sort-name = Name
ability-cannot-add-full = Cannot add: all 20 slots are taken.
ability-cannot-add-capacity = Cannot add: it takes { $cost }p and { $free }p are free.
ability-replaces = Replaces { $ability }.
ability-equipped = Already equipped.
ability-unique-equipped = Already equipped; the game gives only one.
ability-max-copies = Cannot add: the game holds at most { $max } of an ability.
ability-cheapest-only = Show cheapest P Cost only
ability-owned-only = Show Abilities present on the save file
ability-over-capacity = The equipped abilities take { $used }p; the Link Power is { $capacity }p.

save-tab-noise-cards = Noise Cards

# Star Force 3: the five equipped Noise Cards.
noise-card-edit-cards = Noise Cards
noise-card-edit-count = { $count } / { $limit }
noise-card-edit-search = Search Noise Cards…
noise-card-invert = Invert Noise Card name and effect
noise-card-sort-suit = Suit
noise-card-sort-number = Number
noise-card-sort-hex = Hex
noise-card-sort-name = Name
noise-card-sort-effect = Effect
noise-card-cannot-add-full = Cannot add: all 5 slots are taken.
noise-card-equipped = Already equipped.
noise-card-replaces = Replaces { $card }.
noise-card-presets = Presets:
noise-card-preset-pick = Pick a hand…
noise-card-preset-apply = Apply
noise-card-preset-move-bug = MoveBug
noise-card-suit-hearts = Hearts
noise-card-suit-diamonds = Diamonds
noise-card-suit-spades = Spades
noise-card-suit-clubs = Clubs
noise-card-hand = Noise Hand
noise-card-hand-none = None
noise-card-hand-bonus = { $hand }: { $bonus }
noise-card-hand-no-bonus = { $hand }: no bonus
noise-card-hand-no-bonus-row = No bonus
noise-card-hand-nothing = None

# Star Force 3: the Overview tab.
save-tab-overview = Overview
sf3-overview-max-hp = MAX HP
sf3-overview-param = Param
sf3-overview-folders = Folder
sf3-ability-program-note = { $program } is required for Noise Forms and Noise Gauge.
sf3-play-time = Play time
sf3-zenny = Zenny
sf3-play-time-tip = The play time the menu shows, in hours and minutes (the game counts 1/60 s at +0x44 of the small block next to the save, and stops at 999:59)
sf3-main-menu-stars = Marks { $count }/8
sf3-star-emblem-ba = Black Ace Star: beat the story's final boss. With the whole top row, the final boss turns into its SP version (flag { $flags })
sf3-star-emblem-rj = Red Joker Star: beat the story's final boss. With the whole top row, the final boss turns into its SP version (flag { $flags })
sf3-star-s-comp = S COMP Star: complete the Standard Class cards in the Library (flag { $flags })
sf3-star-m-comp = M COMP Star: complete the Mega Class cards in the Library (flag { $flags })
sf3-star-g-comp = G COMP Star: complete the Giga Class cards in the Library (flag { $flags })
sf3-star-ss = SS Star: beat Sirius in the Black Hole Server (flag { $flags })
sf3-star-aj = AJ Star: beat AcidAceBB or DreadJokerRR. The 3 bottom-row stars unlock CrimsonDragonΣ in the Outer Astro Waves (this version's flag { $flags })
sf3-star-sigma = Σ Star: beat MoonDestroyerΣ, ApolloFlameΣ and SiriusΣ. The 3 bottom-row stars unlock CrimsonDragonΣ in the Outer Astro Waves (flags { $flags })
sf3-star-rogue = Rogue Star: beat RogueZZ. The 3 bottom-row stars unlock CrimsonDragonΣ in the Outer Astro Waves (flag { $flags })
sf3-overview-support-default = Default
sf3-overview-mega = Mega
sf3-overview-giga = Giga
sf3-overview-support = Supt
sf3-overview-none = None
sf3-overview-off = Turned off
sf3-overview-off-in-folder = Off in folder
sf3-overview-from-noise-cards = From the Noise Cards
sf3-overview-from-noise-cards-off = From the Noise Cards, which are turned off: not used in battle
sf3-overview-mega-weapon = Weapon
sf3-overview-weapon-attack = Attack
sf3-overview-weapon-rapid = Rapid
sf3-overview-weapon-charge = Charge
sf3-overview-weapon-not-owned = Not owned: battles use the first Mega Weapon. Picking it again marks it owned.
sf3-overview-white-card = White Card
sf3-overview-only-effects = Show only abilities effect list
sf3-overview-section-hide = Hide section
sf3-overview-and = &
sf3-overview-go-to = Go to { $tab }
sf3-overview-section-show = Show section
sf3-overview-hp-memory-edit = Edit HP Memories
sf3-overview-hp-memory = HP Memories
sf3-overview-hp-memory-back = Back to Overview
sf3-overview-hp-memory-hint = +{ $hp } MAX HP each, up to { $max }
sf3-overview-hp-memory-base = Base MAX HP
sf3-overview-hp-memory-base-hint = 100 + the HP Memories, at most 1000
sf3-link-power-edit = Edit NPC Brothers and Brother battles
sf3-link-power-title = Link Power
sf3-link-power-back = Back
sf3-link-power-brothers = Brothers
sf3-link-power-brothers-hint = each real Brother's given Link Power, at most 130
sf3-link-power-team = Team bonus
sf3-link-power-team-hint = 50 for 1 real Brother on your team, +10 each up to 100
sf3-link-power-npcs = NPC Brothers
sf3-link-power-npcs-hint = the characters the story makes your Brothers
sf3-link-power-battles = Brother battles
sf3-link-power-battles-hint = from battles against your Brothers, at most 120
sf3-link-power-total = Link Power
sf3-link-power-total-hint = at most 1900; every change here also stores it (now { $stored })
sf3-link-power-npc-list-hint = the story's NPC Brother list (+0x3AB4) has 15 places, { $used } in use
sf3-link-power-character = Character { $id }
sf3-link-power-help-quest = Help quest done (+{ $with })
sf3-link-power-help-quest-tip = a story flag ({ $flag }) the game sets when the help quest is finished
sf3-link-power-other-character = in the list, gives no Link Power
sf3-link-power-battles-field-hint = +0x3D19: +1 for each wireless or online battle against one of your Brothers, counted up to { $max }

# Star Force 3: the Miscellaneous tab.
save-tab-miscellaneous = Miscellaneous
sf3-check-clean = Clean
sf3-check-cheated = Cheated
sf3-check-zenny = Zenny check
sf3-check-zenny-description = sets the check value at +0x6D8 as either "Clean" (Zenny XOR 0x02312890) or "Cheated" (any other value)
sf3-check-card-list = Battle Card list status
sf3-check-card-list-description = sets the anti-cheat flag at +0x92 as either "Clean" (0x00A1, which also recalculates every card's check byte) or "Cheated" (0). The game sets it to 0 itself when it needs Crimson Meteor's or Acid Arrest's art and that card's check byte or owner key is wrong
sf3-check-ability-list = Ability list status
sf3-check-ability-list-description = sets the anti-cheat flag at +0x770 as either "Clean" (0x65, which also recalculates every ability's check byte) or "Cheated" (0). The game sets it to 0 itself when an ability's check byte is wrong
sf3-misc-items = Items
sf3-misc-cheat-flags = Cheat Flags
sf3-misc-transformation-archive = Transformation Archive
sf3-archive-title = Transformation Archives
sf3-archive-hint = each folder can hold one archive (folder entry +2). The game itself only puts them on Folders 1-3, but Folder 4 loads one too. In battle the folder's cards are replaced with the archive's premade folder and Mega Man fights in its Noise form; the folder's own cards stay in the save. Only the Japanese carts let you put one on or take one off in game
sf3-archive-none = None
sf3-archive-locked = Locked, no archive ({ $value })
sf3-archive-locked-note = not an archive: the folder is only locked and skips the folder rules
sf3-archive-noise = { $noise } in battle
sf3-archive-hp = the game wants { $needed } base HP to put this on (now { $hp })
sf3-misc-records = Records
sf3-records-title = Boss records
sf3-records-hint = each boss's best time sets its Galaxy Advance's damage: 12.00 seconds or less gives the top value, one step down every 2 seconds to 32.00, the lowest above that or with no time. The best time is the fastest of yours and your real Brothers'
sf3-records-damage = GA
sf3-records-damage-tip = { $card }'s damage, as the Record screen shows it: the value the best time gives (the top one with this element's GA+ ability), plus the folder's element, Sword and Break bonuses
sf3-records-own-tip = Your time
sf3-records-best-tip = The best time among you and your real Brothers
sf3-records-listed = Listed in game
sf3-records-not-listed = Not listed in game yet (its flag is off); its time still counts
sf3-records-rankings = Brother Rankings
sf3-records-times = Times
sf3-records-set-all-zero = Set all times to 0:00.00
sf3-records-times-cap = the game only displays up to 9:59.99 but the save can hold up to 59:59.99
sf3-records-has-time-tip = Has a time (unticked: no time, as before the boss is beaten)
sf3-records-no-time = no time
sf3-records-not-counted = not a real Brother, so its time ({ $time }) doesn't count
sf3-records-no-cart = Needs the game's ROM for the bosses and their Galaxy Advances
sf3-items-sub-cards = Sub Cards
sf3-items-key-items = Mr. Hertzes and Noise Frags
sf3-items-key-items-hint = 0 to { $max }: Mr. Hertz counts the Mr. Hertzes saved for his square, Noise Frags are the Noise Frag Trader's currency
sf3-items-sub-cards-hint = 0 to { $max }; the game's count total (+0x760) follows, so the Cheat Flag for the Sub Card list check stays as it is
sf3-items-opponent-noise = Opponent Noise
sf3-items-opponent-noise-hint = the Wi-Fi opponents you beat, kept for Opponent Noise Brother slots; a slot keeps the copy it took
sf3-items-owned = Kept
sf3-items-empty = (not kept)
sf3-items-white-card = White Card
sf3-check-sub-card-list = Sub Card list status
sf3-check-sub-card-list-description = sets the anti-cheat flag at +0x75F as either "Clean" (0xAC, which also raises the Sub Card count total at +0x760 to the sum of the counts if it's lower) or "Cheated" (0). The game sets it to 0 itself when the counts add up to more than that total
sf3-check-mystery-data = Mystery Data check
sf3-check-mystery-data-description = sets the byte at +0x3D18 as either "Clean" (0) or "Cheated" (1). The game sets it to 1 itself when a Mystery Data's value or item doesn't match its entry in the ROM as you open it, which only a memory cheat can cause
sf3-check-code-mismatch = Game code check
sf3-check-code-mismatch-description = sets the byte at +0x3D1A as either "Clean" (0) or "Cheated" (1). The game sets it to 1 itself when 64 bytes of its code in memory no longer match the copy it took at startup
sf3-owner-key = Crimson Meteor/Acid Arrest owner key
sf3-owner-key-description = sets the owner keys at +0x3D1C and +0x3D20 as either "Matching" (calculated from the player ID) or "Mismatching" (any other value). Without a matching key, those 2 cards show up as "????" with no card art in menus, and in battle the game swaps them for the empty card "None" when selected: no damage shown, and they do nothing. The game also sets the flag at +0x92 to 0 itself when it needs their art
sf3-owner-key-matching = Matching
sf3-owner-key-mismatching = Mismatching

# Star Force 3: the Folder tab's controls in the bar above the tabs.
sf3-folder-n = Folder { $folder }
sf3-folder-equipped = Equipped
sf3-folder-brother-n = Brother { $brother }
sf3-brother-folders-mega = Mega
sf3-brother-folders-giga = Giga
sf3-brother-folders-advanced-mode = Advanced Mode
sf3-brother-folders-one-mega = 1 more Mega in the folder
sf3-brother-folders-one-giga = 1 more Giga in the folder
sf3-brother-folders-more-mega = { $mega } more Mega in the folder
sf3-brother-folders-more-giga = { $giga } more Giga in the folder
sf3-brother-folders-more-both = { $mega } more Mega and { $giga } more Giga in the folder
sf3-brother-folders-opposing-giga = opposing version Giga detected
sf3-brother-folders-advanced-hint-one = turn on Advanced Mode to view it
sf3-brother-folders-advanced-hint-more = turn on Advanced Mode to view them
sf3-brother-folders-fill-tip = Pro tip: Right-clicking a card, here or in the list, fills every empty slot with it
sf3-brother-folders-cannot-add-full = Cannot add: every Brother already has one.
sf3-brother-folders-cannot-add-version = Cannot add: every { $version } Brother already has one.
sf3-folder-equip = Equip
sf3-folder-name = Name
sf3-folder-transformation-archive = Mark as Transformation Archive folder
sf3-folder-transformation-archive-tip = not editable in-game; ignores folder rules
sf3-folder-show-original = Show original cards
sf3-folder-no-archive = No Archive
sf3-noise-overridden-by = Overridden by
sf3-folder-never-editable = Folder 4 can never be edited in game

save-tab-brothers = Brothers

# Star Force 3: Mega Man's profile and the six Brother slots.
brother-link-power = Link Power { $power }
brother-link-power-given = +{ $power } Link Power
brother-slot = Brother { $slot }
brother-player = Player
brother-no-name = (no name)
brother-slot-empty = Empty
brother-no-access = NO ACCESS
brother-slot-pending = Pending
brother-slot-brother = Brother
brother-slot-server = BCD Access Port
brother-slot-opponent-noise = Opponent Noise
brother-slot-other = Unknown ({ $kind })
brother-server-satellite = Satellite Server LV{ $level }
brother-server-meteor = Meteor Server LV{ $level }
brother-server-named = { $server } { $name }
brother-server-satellite-kind = Satellite Server
brother-server-meteor-kind = Meteor Server
brother-server-level = LV{ $level }
brother-field-slot = Slot type
brother-hint-slot = type of entry in the brother slot
brother-field-server = Server
brother-server-zoom = Expand view
brother-server-back = Back to Brother Editor
brother-hint-server = its Brother card offers cards from these 35
brother-field-opponent-noise = Opponent Noise
brother-hint-opponent-noise = a Wi-Fi opponent you beat; picking one copies its name, Noise and White Cards
brother-opponent-noise-pick = Opponent Noise Item
brother-opponent-noise-none = No Opponent Noise left (none kept, or all in slots)
brother-mega-man = Mega Man
brother-back = Back to Brothers
brother-field-name = Name
brother-field-message = Message
brother-field-team = Team
brother-field-team-logo = Team logo
brother-logo-import = Import PNG…
brother-logo-export = Export PNG…
brother-logo-import-title = Import Team logo
brother-logo-export-title = Export Team logo
brother-logo-bad-file = Couldn't read { $file }: { $error }
brother-logo-bad-size = The picture is { $width }x{ $height }. A Team logo must be exactly 40x48.
brother-logo-too-many-colors = The picture has { $count } colors. A Team logo holds at most 15, plus transparent.
brother-logo-export-failed = Couldn't save { $file }: { $error }
brother-logo-own = Own picture
brother-logo-team = Team logo { $number }
brother-logo-unknown = Unknown ({ $number })
brother-team-bonus = In a team
sf3-brothers-paste-all = Paste here to copy to all Brother slots
brother-copy = Copy this profile
brother-paste = Paste the copied profile here
brother-edit = Edit this profile
brother-menu-copy = Copy
brother-menu-paste = Paste
brother-menu-paste-empty = Paste to all empty slots
sf3-brothers-to-team = Put all Brothers in your team
sf3-brothers-to-team-tip = Gives every Brother your team name and ticks "In a team". BCD Access Ports and Opponent Noise stay out of the team
sf3-brothers-to-team-done = Every Brother is already in your team
sf3-brothers-to-team-no-name = Your profile has no team name to give them
brother-team-bonus-tip = The Brother counts as on your team when the team names match and this option is ticked
brother-enabled-in-folder = Enabled in folder
brother-on-players-team = On the player's team
sf3-turned-on = Turned On
sf3-purposes-turned-on-tip = The game's Purpose Card switch: off, no Purpose applies
sf3-player-white-card-turned-on = Player White Cards Turned On
sf3-player-white-card-turned-on-tip = The game's White Cards switch: off, the player's White Cards won't appear in the Custom Screen
sf3-noise-cards-turned-on-tip = The game's Noise Card switch: off, the Noise Cards and the Noise Hand bonuses don't apply
brother-field-purpose = Purpose
brother-field-link-power-shown = Link Power shown
brother-field-link-power-given = Link Power given
brother-field-ds-wireless = DS Wireless battles / wins
brother-field-online = Online battles / wins
brother-hint-chars = up to { $count } characters
brother-hint-message = two lines of up to 16 characters
brother-hint-team-logo = 40x48, 15 colors and transparent
brother-hint-max = 0 to { $max }
brother-hint-link-power-shown = 0 to { $max }, the game sets it to 1900 if it's higher than that. 
brother-hint-link-power-stored = 0 to { $max }, not shown anywhere in-game as it gets automatically recomputed by the game.
brother-field-link-power-calculated = Calculated Link Power
brother-hint-link-power-calculated = what the game computes: Brothers, team bonus, NPC Brothers and Brother battles
brother-hint-link-power-given = 0 to { $max }; legit Brothers give 10 to 130
brother-field-noise = Noise form
brother-hint-noise-rogue = Rogue Noise can't normally be a brother
brother-hint-too-many-servers = The game allows at most { $max } BCD Access Port slots; this save has more.
brother-hint-rogue-player = With Rogue Noise, Mega Man can't have Brothers or Opponent Noise. In game, a real Brother makes him drop Rogue for his previous form.
brother-hint-noise-none = Mega Man always has a Noise form once he gets Noise Change (Chapter 4)
brother-field-version = Game version
brother-hint-version = which game this Brother plays
brother-version-black-ace = Black Ace
brother-version-red-joker = Red Joker
noise-form-none = No Noise
noise-form-libra = Libra Noise
noise-form-corvus = Corvus Noise
noise-form-cancer = Cancer Noise
noise-form-gemini = Gemini Noise
noise-form-ophiuca = Ophiuca Noise
noise-form-cygnus = Cygnus Noise
noise-form-taurus = Taurus Noise
noise-form-virgo = Virgo Noise
noise-form-crown = Crown Noise
noise-form-wolf = Wolf Noise
noise-form-rogue = Rogue Noise
brother-flavor = Flavor text
brother-field-fav-card = Favorite Battle Card
brother-field-fav-boss = Favorite Boss
brother-field-weakness = Weakness
brother-field-hometown = Hometown
brother-field-fav-sport = Favorite Sport
brother-field-one-liner = One-liner
brother-field-disliked-food = Disliked Food
brother-field-fav-game = Favorite Game
brother-hint-weakness = empty shows the Noise's default
brother-hint-not-shown = not shown in game

# Star Force 3: the Purpose Card, the profiles' Purposes in their order.
save-tab-purpose = Purpose Card
purpose-edit-purposes = Purposes
purpose-edit-count = { $count } / { $limit } set
purpose-edit-fill-tip = Pro tip: Right-clicking a Purpose fills every empty slot with it
purpose-order-tip = Purposes are applied top to bottom, non-stacking overlapping effects get overridden by lower Purposes
purpose-none = No Purpose
purpose-off-team = Not on your team: this Purpose doesn't apply.
purpose-off-team-short = not on your team
purpose-cannot-add-full = Cannot add: every profile on the card has a Purpose.
purpose-not-on-card = Not on the Purpose Card: the game doesn't show it, and its Purpose doesn't count.
purpose-not-on-card-short = not on the card
purpose-put-back = Put back on the Purpose Card (last place)
purpose-0 = Ultimate Battle Master
purpose-1 = Ultimate Fire Master
purpose-2 = Ultimate Aqua Master
purpose-3 = Ultimate Elec Master
purpose-4 = Ultimate Wood Master
purpose-5 = Ultimate Sword Master
purpose-6 = Ultimate Break Master
purpose-7 = Ultimate Guard Master
purpose-8 = Ultimate Paralyze Master
purpose-9 = Ultimate Finalize
purpose-effect-0 = Normal cards 3+ Attack Stars, Mad Vulcan CS
purpose-effect-1 = Fire cards 3+ Attack Stars, Mech Flame CS
purpose-effect-2 = Aqua cards 3+ Attack Stars, Ice Panel (all opponent panels)
purpose-effect-3 = Elec cards 3+ Attack Stars, GNull Panel (all opponent panels)
purpose-effect-4 = Wood cards 3+ Attack Stars, Grass Panel (all panels)
purpose-effect-5 = Sword cards 3+ Attack Stars, Super Barrier
purpose-effect-6 = Break cards 3+ Attack Stars, Drill Arm CS
purpose-effect-7 = Finalize Turn +1, Holy Panel (own row), Aura
purpose-effect-8 = Plasma Spread CS, Paralyze Panel (all opponent panels)
purpose-effect-9 = Finalize Turn +2, Access Lv +1, Cannon CS

# Star Force 3: each profile's White Card set, four Standard cards.
save-tab-white-cards = White Cards
save-tab-brother-folders = Brother Folders
white-cards-none = No White Cards
white-cards-fallback = If the Brother slot has an invalid or no White Cards set, the game defaults to these cards. 
white-cards-edit-profiles = Profiles
white-cards-edit-search = Search card names or set numbers
white-cards-sort-hex = Hex
white-cards-sort-name = Name
white-cards-fill-tip = Pro tip: Right-clicking a White card set, or a profile's set, fills every empty slot with it
white-cards-cannot-add-full = Cannot add: every profile already has a White Card set.
purpose-bonuses = Bonuses
purpose-bonuses-none = None
purpose-bonus-finalize-turns = Finalize Turn +{ $count }
purpose-bonus-access-lv = Access Lv +{ $count }
purpose-bonus-attack-stars = { $kind } Attack Stars +{ $count }
purpose-stars-normal = Normal
purpose-stars-fire = Fire
purpose-stars-aqua = Aqua
purpose-stars-elec = Elec
purpose-stars-wood = Wood
purpose-stars-sword = Sword
purpose-stars-break = Break
purpose-bonus-cannon-cs = Cannon CS
purpose-bonus-mad-vulcan-cs = Mad Vulcan CS
purpose-bonus-mech-flame-cs = Mech Flame CS
purpose-bonus-drill-arm-cs = Drill Arm CS
purpose-bonus-plasma-spread-cs = Plasma Spread CS
purpose-bonus-super-barrier = Super Barrier
purpose-bonus-aura = Aura
purpose-bonus-grass-panel = Grass Panel (all panels)
purpose-bonus-ice-panel = Ice Panel (all opponent panels)
purpose-bonus-gnull-panel = GNull Panel (all opponent panels)
purpose-bonus-holy-panel = Holy Panel (own row)
purpose-bonus-paralyze-panel = Paralyze Panel (all opponent panels)

deck-mb = { $used }/{ $capacity }MB
deck-mb-uncapped = { $used }MB
deck-slot-in = Slot-in { $max }MB

# BN5DS: which of the cartridge's two teams a file plays, named by its
# leader the way the cart's own file select names it. The navi comes off
# the cart, so only the line around it is translated.
bn5ds-leader = Leader
bn5ds-team-none = (none)
bn5ds-chip-attack = Card
bn5ds-partycust-add = Add program
bn5ds-partycust-empty = No programs
build-violation-partycust-gauge = { $used ->
    [one] Customizer gauge uses 1 block; the limit is { $limit }.
   *[other] Customizer gauge uses { $used } blocks; the limit is { $limit }.
}
build-violation-partycust-gauge-with-program = { $cost ->
    [one] This program uses 1 block; the total is { $used }; the limit is { $limit }.
   *[other] This program uses { $cost } blocks; the total is { $used }; the limit is { $limit }.
}
build-violation-partycust-copies = { $used ->
    [one] 1 copy equipped; the limit is { $limit }.
   *[other] { $used } copies equipped; the limit is { $limit }.
}
