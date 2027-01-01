play-play = Воспроизвести
save-tab-cover = Покрытие
save-review = Просмотреть
save-tab-folder = Папка
save-copy = Копировать
copied = Скопировано!
save-edit = Изменить
save-edit-save = Сохранить
save-edit-cancel = Отмена
folder-edit-folder = Папка
folder-edit-count = { $count } / { $limit }
folder-edit-mega = Мега { $used } / { $limit }
folder-edit-giga = Гига { $used } / { $limit }
folder-edit-custom = { $name } { $used } / { $limit }
build-violation = { $subject }: { $reason }
build-violation-chip-illegal-for-game = Недопустимо в этой игре или версии.
build-violation-too-many-copies-of-chip = { $used ->
    [one] Установлена { $used } копия; лимит — { $limit }.
    [few] Установлены { $used } копии; лимит — { $limit }.
   *[other] Установлено { $used } копий; лимит — { $limit }.
}
folder-cannot-add-full = Нельзя добавить: папка заполнена.
save-edit-sort = Сортировка
save-edit-clear = Очистить всё
folder-sort-id = ID
folder-sort-name = Название
folder-sort-attack = Атака
folder-sort-element = Элемент
save-empty = В этом сохранении нет данных для этого вида.

# Sango localization
folder-group-cards = Группировать по карте
sf3-folder-show-white-cards = Показать белые карты
sf3-folder-show-brother-cards = Показать карты слотов Brother
save-view-widen = Расширить вид построения
save-view-narrow = Сократить вид построения
folder-edit-search-cards = Поиск карт…
folder-edit-limits-or = Или
folder-edit-lone-tag = Только одна карта TAG: выберите вторую или снимите TAG. Игра выпускает из редактирования папки только без карт TAG или с двумя.
folder-edit-copies-tip = Совет: щёлкните правой кнопкой по стандартной карте, чтобы добавить в папку до пяти её экземпляров с учётом свободного места.
build-card-unknown = Карта #{ $id }
build-violation-folder-not-full-cards =
    { $required ->
        [one] В папке { $used } из { $required } обязательной карты.
        [few] В папке { $used } из { $required } обязательных карт.
       *[other] В папке { $used } из { $required } обязательных карт.
    }
build-violation-too-many-mega-cards =
    { $used ->
        [one] В папке { $used } мегакарта. Максимум: { $limit }.
        [few] В папке { $used } мегакарты. Максимум: { $limit }.
       *[other] В папке { $used } мегакарт. Максимум: { $limit }.
    }
build-violation-too-many-giga-cards =
    { $used ->
        [one] В папке { $used } гигакарта. Максимум: { $limit }.
        [few] В папке { $used } гигакарты. Максимум: { $limit }.
       *[other] В папке { $used } гигакарт. Максимум: { $limit }.
    }
build-violation-too-many-custom-cards =
    { $used ->
        [one] В папке { $used } карта типа { $name }. Максимум: { $limit }.
        [few] В папке { $used } карты типа { $name }. Максимум: { $limit }.
       *[other] В папке { $used } карт типа { $name }. Максимум: { $limit }.
    }
folder-cannot-add-card-limit = Нельзя добавить: папка уже содержит { $current }; лимит — { $limit }.
folder-cannot-add-mega-card-limit =
    { $current ->
        [one] Нельзя добавить: в папке уже { $current } мегакарта. Максимум: { $limit }.
        [few] Нельзя добавить: в папке уже { $current } мегакарты. Максимум: { $limit }.
       *[other] Нельзя добавить: в папке уже { $current } мегакарт. Максимум: { $limit }.
    }
folder-cannot-add-giga-card-limit =
    { $current ->
        [one] Нельзя добавить: в папке уже { $current } гигакарта. Максимум: { $limit }.
        [few] Нельзя добавить: в папке уже { $current } гигакарты. Максимум: { $limit }.
       *[other] Нельзя добавить: в папке уже { $current } гигакарт. Максимум: { $limit }.
    }
folder-cannot-add-custom-card-limit =
    { $current ->
        [one] Нельзя добавить: в папке уже { $current } карта типа { $name }. Максимум: { $limit }.
        [few] Нельзя добавить: в папке уже { $current } карты типа { $name }. Максимум: { $limit }.
       *[other] Нельзя добавить: в папке уже { $current } карт типа { $name }. Максимум: { $limit }.
    }
save-edit-sort-ascending = По возрастанию
save-edit-sort-descending = По убыванию
folder-sort-hex = Шестнадцатеричный
folder-sort-abcd = ABCD
folder-sort-color = Цвет
folder-sort-number = Номер
save-tab-abilities = Способности
# Star Force: the Ability Wave. A "P value" is what an ability takes of
# the wave's capacity, Mega Man's Link Power.
ability-edit-abilities = Способности
ability-edit-count = { $count } / { $limit }
ability-link-power = Сила связи
ability-wave = { $used }p / { $capacity }p
ability-remaining = Остаток
ability-remaining-value = { $remaining }p
ability-edit-search = Искать способности…
ability-sort-id = ID
ability-sort-hex = Шестнадцатеричный
ability-sort-p-value = Значение P
ability-sort-name = Имя
ability-cannot-add-full = Нельзя добавить: все 20 слотов заполнены.
ability-cannot-add-capacity = Нельзя добавить: требуется { $cost }p и { $free }p свободны.
ability-replaces = Заменяет { $ability }.
ability-equipped = Уже экипировано.
ability-unique-equipped = Уже экипировано; игра предоставляет только одно.
ability-max-copies = Нельзя добавить: игра может содержать максимум { $max } способности.
ability-cheapest-only = Показывать только самую дешевую стоимость P
ability-owned-only = Показывать способности, присутствующие в файле сохранения
ability-over-capacity = Экипированные способности требуют { $used }p; Сила Связи — { $capacity }p.
ability-error-unique = { $ability } экипировано { $count } раз; игра предоставляет только одно.
ability-error-copies = { $ability } экипировано { $count } раз; игра может содержать максимум { $max }.
save-tab-noise-cards = Карты Noise
# Star Force 3: the five equipped Noise Cards.
noise-card-edit-cards = Карты шума
noise-card-edit-count = { $count } / { $limit }
noise-card-edit-search = Поиск карт шума…
noise-card-invert = Обратить имя и эффект карты шума
noise-card-sort-suit = Вид карты
noise-card-sort-number = Число
noise-card-sort-hex = Шестнадцатеричное число
noise-card-sort-name = Имя
noise-card-sort-effect = Эффект
noise-card-cannot-add-full = Нельзя добавить: все 5 слотов заняты.
noise-card-equipped = Уже экипировано.
noise-card-clash-same-card = одна и та же карта экипирована больше одного раза
noise-card-clash-jokers = экипировано больше одного джокера
noise-card-clash-suit-rank = у двух экипированных карт одинаковые масть и ранг
noise-card-replaces = Заменяет { $card }.
noise-card-presets = Предустановки
noise-card-preset-pick = Выбрать руку…
noise-card-preset-apply = Применить
noise-card-preset-move-bug = Перемещение ошибки
noise-card-suit-hearts = Червы
noise-card-suit-diamonds = Бубны
noise-card-suit-spades = Пики
noise-card-suit-clubs = Трефы
noise-card-hand = Рука шума
noise-card-hand-none = Ничего
noise-card-hand-bonus = { $hand }: { $bonus }
noise-card-hand-no-bonus = { $hand }: нет бонуса
noise-card-hand-no-bonus-row = Нет бонуса
noise-card-hand-nothing = Нет карт
# Star Force 3: the Overview tab.
save-tab-overview = Обзор
sf3-overview-max-hp = МАКС HP
sf3-overview-param = Параметр
sf3-overview-folders = Папка
sf3-ability-program-note = { $program } требуется для форм шума и шкалы шума.
sf3-play-time = Время игры
sf3-zenny = Зенни
sf3-play-time-tip = Время игры, которое показывает меню, в часах и минутах (игра считает 1/60 с на +0x44 малого блока рядом со сохранением, и останавливается на 999:59)
sf3-main-menu-stars = Отметки { $count }/8
sf3-star-emblem-ba = Чёрный Валет: победить финального босса истории. С целой верхней строкой, финальный босс превращается в его SP-версию (флаг { $flags })
sf3-star-emblem-rj = Красный Валет: победить финального босса истории. С целой верхней строкой, финальный босс превращается в его SP-версию (флаг { $flags })
sf3-star-s-comp = С COMP Star: завершить стандартные карты в библиотеке (флаг { $flags })
sf3-star-m-comp = М COMP Star: завершить мега-карты в библиотеке (флаг { $flags })
sf3-star-g-comp = Г COMP Star: завершить гига-карты в библиотеке (флаг { $flags })
sf3-star-ss = SS Star: победить Сириуса в сервере Чёрной Дыры (флаг { $flags })
sf3-star-aj = Звезда AJ: победите AcidAceBB или DreadJokerRR. Три звезды нижнего ряда открывают бой с CrimsonDragonΣ в Outer Astro Waves (флаг этой версии — { $flags }).
sf3-star-sigma = Звезда Σ: победите MoonDestroyerΣ, ApolloFlameΣ и SiriusΣ. Три звезды нижнего ряда открывают бой с CrimsonDragonΣ в Outer Astro Waves (флаги — { $flags }).
sf3-star-rogue = Звезда Rogue: победите RogueZZ. Три звезды нижнего ряда открывают бой с CrimsonDragonΣ в Outer Astro Waves (флаг — { $flags }).
sf3-overview-support-default = По умолчанию
sf3-overview-mega = Мега
sf3-overview-giga = Гига
sf3-overview-support = Помощь
sf3-overview-none = Нет
sf3-overview-off = Выключено
sf3-overview-off-in-folder = Выключено в папке
sf3-overview-from-noise-cards = От карт шума
sf3-overview-from-noise-cards-off = От карт шума, которые выключены: не используются в битве
sf3-overview-mega-weapon = Оружие
sf3-overview-weapon-attack = Атака
sf3-overview-weapon-rapid = Быстрое
sf3-overview-weapon-charge = Зарядка
sf3-overview-weapon-not-owned = Не принадлежит: битвы используют первое оружие Мега. Выбор его снова помечает как принадлежащее.
sf3-overview-only-effects = Показывать только список эффектов способностей
sf3-overview-section-hide = Скрыть раздел
sf3-overview-and = &
sf3-overview-go-to = Перейти к { $tab }
sf3-overview-section-show = Показать раздел
sf3-overview-hp-memory-edit = Редактировать воспоминания HP
sf3-overview-hp-memory = Воспоминания HP
sf3-overview-hp-memory-back = Вернуться к обзору
sf3-overview-hp-memory-hint = +{ $hp } MAX HP каждый, до { $max }
sf3-overview-hp-memory-base = Базовый MAX HP
sf3-overview-hp-memory-base-hint = 100 + воспоминания HP, максимум 1000
sf3-link-power-edit = Редактировать NPC-братьев и битвы братьев
sf3-link-power-title = Сила связи
sf3-link-power-back = Назад
sf3-link-power-brothers = Братья
sf3-link-power-brothers-hint = Сила связи каждого настоящего брата, максимум 130
sf3-link-power-team = Бонус команды
sf3-link-power-team-hint = 50 за одного настоящего брата в команде, +10 каждый до 100
sf3-link-power-npcs = NPC-братья
sf3-link-power-npcs-hint = Персонажи, которых история делает вашими братьями
sf3-link-power-battles = Битвы братьев
sf3-link-power-battles-hint = От битв против ваших братьев, максимум 120
sf3-link-power-total = Сила связи
sf3-link-power-total-hint = Максимум 1900; любое изменение здесь также сохраняет его (сейчас { $stored })
sf3-link-power-npc-list-hint = Список NPC-братьев в истории (+0x3AB4) имеет 15 мест, { $used } в использовании
sf3-link-power-character = Персонаж { $id }
sf3-link-power-help-quest = Помощь в квесте выполнена (+{ $with })
sf3-link-power-help-quest-tip = Флаг истории ({ $flag }) устанавливается игрой при завершении квеста
sf3-link-power-other-character = В списке, не дает силы связи
sf3-link-power-battles-field-hint = +0x3D19: +1 за каждую беспроводную или онлайн-битву против одного из ваших братьев, до { $max }
# Star Force 3: the Miscellaneous tab.
save-tab-miscellaneous = Разное
sf3-check-clean = Без нарушений
sf3-check-cheated = С нарушениями
sf3-check-needs-rom = Нужен ROM SF3
sf3-check-zenny = Проверка Зенни
sf3-check-zenny-description = Устанавливает значение проверки в +0x6D8 как «Очистить» (Зенни XOR 0x02312890) или «Победа» (любое другое значение)
sf3-check-card-list = Статус списка карт боя
sf3-check-card-list-description = Устанавливает флаг противозлоупотребления в +0x92 как «Очистить» (0x00A1, также пересчитывает проверочный байт каждой карты) или «Победа» (0). Игра сама устанавливает его в 0, когда ей нужно изображение Crimson Meteor или Acid Arrest и проверочный байт или ключ владельца этой карты неверны
sf3-check-ability-list = Статус списка способностей
sf3-check-ability-list-description = Устанавливает флаг противодействия нарушению правил по адресу +0x770 как «Чистый» (0x65, что также пересчитывает байт проверки каждой способности) или «Нарушение» (0). Игра сама устанавливает его в 0, если байт проверки способности неверен
sf3-misc-items = Предметы
sf3-misc-cheat-flags = Флаги читов
sf3-misc-transformation-archive = Архив трансформации
sf3-archive-title = Архивы трансформации
sf3-archive-hint = В каждой папке может быть один архив (запись папки +2). Игра помещает архивы только в папки 1–3, но папка 4 тоже может загрузить архив. В бою используются готовые карты архива, а Mega Man принимает его форму Noise. Исходные карты остаются в сохранении. Добавить или снять архив прямо в игре можно только в японских версиях.
sf3-archive-none = Нет архива
sf3-archive-locked = Заблокировано, архива нет ({ $value })
sf3-archive-locked-note = Не архив: папка только заблокирована и пропускает правила папки
sf3-archive-noise = { $noise } в бою
sf3-archive-hp = Игра хочет { $needed } базового HP, чтобы поставить это (теперь { $hp })
sf3-misc-records = Рекорды
sf3-misc-camera = Камера
sf3-camera-title = Камера в бою
sf3-camera-hint = Режим камеры, выбранный на экране паузы в бою (+0x7118). Он изменяет только крупный план, когда Мега Мэн шагает вперёд, чтобы использовать карту; «Выключено» сохраняет камеру неподвижной. Экран паузы отключен в беспроводных боях, поэтому используется сохранённый режим
sf3-camera-mode = Режим камеры
sf3-camera-normal = Обычная
sf3-camera-side = Сбоку
sf3-camera-off = Выкл.
sf3-camera-unknown = Неизвестно ({ $value })
sf3-records-title = Рекорды боссов
sf3-records-hint = Лучшее время на каждом боссе определяет урон его Galaxy Advance. При времени до 12,00 секунды включительно урон максимален. Затем он снижается на одну ступень каждые 2 секунды, вплоть до 32,00 секунды. При худшем времени или без результата урон минимален. Учитывается самое быстрое время среди вас и ваших настоящих братьев.
sf3-records-damage = GA
sf3-records-damage-tip = Урон { $card }, как показывает экран записей: значение лучшего времени (самое высокое с этим элементом GA+), плюс бонусы элемента папки, меча и разрушения
sf3-records-own-tip = Ваше время
sf3-records-best-tip = Лучшее время среди вас и ваших настоящих Братов
sf3-records-listed = Записано в игре
sf3-records-not-listed = Ещё не записано в игре (флаг выключен); время всё равно считается
sf3-records-rankings = Рейтинг братьев
sf3-records-times = Время
sf3-records-set-all-zero = Установить всё время в 0:00.00
sf3-records-times-cap = Игра отображает только до 9:59.99, но сохранение может хранить до 59:59.99
sf3-records-has-time-tip = Есть время (не отмечено: нет времени, до победы над боссом)
sf3-records-no-time = Нет времени
sf3-records-not-counted = Не настоящий Брат, поэтому его время ({ $time }) не считается
sf3-records-no-cart = Требуется ROM игры для боссов и их Galaxy Advances
sf3-items-sub-cards = Подкарты
sf3-items-key-items = Ключевые предметы
sf3-items-key-items-hint = 0 до { $max }: Mr. Hertz считает сохранённых Mr. Hertzes для своего квадрата, а Noise Frags — это валюта у торговца Noise Frag
sf3-items-sub-cards-hint = 0 до { $max }; общее количество в игре (+0x760) следует, поэтому флаг подмены для проверки списка Подкарт остаётся как есть
sf3-items-opponent-noise = Шум противника
sf3-items-opponent-noise-hint = Враги Wi-Fi, которых вы победили, сохраняются для слотов Братов-противников; слот сохраняет копию, которую он взял
sf3-items-owned = Сохранено
sf3-items-empty = (не сохранено)
sf3-items-white-card = Белая карта
sf3-check-sub-card-list = Статус списка Подкарт
sf3-check-sub-card-list-description = Устанавливает флаг противодействия подмене по адресу +0x75F как «Чистый» (0xAC, который также повышает общее количество Подкарт по адресу +0x760 до суммы количеств, если оно меньше) или «Подмена» (0). Игра сама устанавливает его в 0, когда сумма количеств превышает это общее значение
sf3-check-mystery-data = Проверка тайной информации
sf3-check-mystery-data-description = Устанавливает байт по адресу +0x3D18 как «Чистый» (0) или «Подмена» (1). Игра сама устанавливает его в 1, когда значение или предмет Тайной информации не соответствуют записи в ROM при открытии, что может быть вызвано только чипом памяти
sf3-check-code-mismatch = Проверка кода игры
sf3-check-code-mismatch-description = Устанавливает байт по адресу +0x3D1A как «Чистый» (0) или «Подмена» (1). Игра сама устанавливает его в 1, когда 64 байта кода в памяти не совпадают с копией, которую она взяла при запуске
sf3-check-online-poweroff = Выключение в онлайн-бою
sf3-check-online-poweroff-clean = Чистый
sf3-check-online-poweroff-set = Выключение
sf3-check-online-poweroff-description = Устанавливает байт по адресу +0x41 малого блока сохранения как «Чистый» (0) или «Выключение» (1). Игра ставит его в 1 и сохраняет в начале онлайн-боя по Wi-Fi, а после боя сбрасывает и снова сохраняет. Если выключить консоль посреди боя, он остаётся 1, и при следующем запуске вместо титульного экрана появляется предупреждение о разрыве связи, которое сбрасывает его и добавляет 1 к онлайн-ничьим Мегамена (не больше 99)
sf3-brother-mark = Проверка наличия Brother Band
sf3-brother-mark-clear = Не установлено
sf3-brother-mark-set = Установлено
sf3-brother-mark-description = Устанавливает значение по адресу +0xCFC как «Не установлено» (0) или «Установлено» (1). Игра ставит 1 в профиле настоящего брата. В собственном профиле Mega Man при значении «Установлено» игра меняет Rogue Noise на «Нет Шума», даже если братьев нет. При выборе Rogue Noise или сохранении с ним ставится «Не установлено»
sf3-owner-key = Ключ владельца Crimson Meteor/Acid Arrest
sf3-owner-key-description = Устанавливает ключи владельца по адресам +0x3D1C и +0x3D20 как «Совпадающий» (вычисляется из ID игрока) или «Не совпадающий» (любое другое значение). Без совпадающего ключа эти 2 карты отображаются как «???» без изображения карт в меню, а в бою игра заменяет их на пустую карту «Нет» при выборе: не показывается урон, и они не делают ничего. Игра также сама устанавливает флаг по адресу +0x92 в 0, когда ей нужно изображение карт
sf3-owner-key-matching = Совпадает
sf3-owner-key-mismatching = Не совпадает
# Star Force 3: the Folder tab's controls in the bar above the tabs.
sf3-folder-n = Папка { $folder }
sf3-folder-equipped = Выбрана
sf3-folder-brother-n = Брат { $brother }
sf3-brother-folders-mega = Mega
sf3-brother-folders-giga = Giga
sf3-brother-folders-add-mega = Добавить Mega
sf3-brother-folders-add-giga = Добавить Giga
sf3-brother-folders-advanced-mode = Расширенный режим
sf3-brother-folders-opposing-giga = Обнаружена противоположная версия Giga
sf3-brother-folders-extra-copies = больше одной копии карты Mega или Giga
sf3-brother-folders-too-many-megas = слишком много карт Mega
sf3-brother-folders-too-many-gigas = слишком много карт Giga
sf3-brother-folders-fill-tip = Совет: щелчок правой кнопкой мыши по карте, здесь или в списке, заполняет все пустые слоты этой картой
sf3-brother-folders-cannot-add-full = Нельзя добавить: ни у одного Брата нет свободных слотов.
sf3-brother-folders-cannot-add-every-brother-has-it = Нельзя добавить: у каждого Брата эта карта уже есть в папке.
sf3-brother-folders-cannot-add-version = Нельзя добавить: ни у одного Брата { $version } нет свободных слотов.
sf3-brother-folders-version-required = Нельзя добавить: требуется { $version } Брат
sf3-card-never-obtainable = Нельзя добавить: эту карту обычно нельзя получить в игре
sf3-card-no-brother-roulette = Нельзя добавить: эта карта не может выпасть в рулетке братьев.
sf3-card-version-only = Нельзя добавить: эту карту можно получить только в { $version }
sf3-folder-equip = Выбрать
sf3-folder-name = Имя папки
sf3-folder-transformation-archive = Отметить как папку архива трансформации
sf3-folder-transformation-archive-tip = В игре эту папку нельзя редактировать. Правила папок к ней не применяются.
sf3-folder-show-original = Показать оригинальные карты
sf3-folder-no-archive = Нет архива
sf3-noise-overridden-by = Замещено
sf3-folder-never-editable = Папку 4 нельзя редактировать в игре.
save-tab-brothers = Братья
# Star Force 3: Mega Man's profile and the six Brother slots.
brother-link-power = Сила связи { $power }
brother-link-power-given = +{ $power } Сила связи
brother-slot = Брат { $slot }
brother-player = Игрок
brother-no-name = (нет имени)
brother-slot-empty = Пустой
brother-no-access = Нет доступа
brother-slot-pending = Ожидание
brother-slot-brother = Брат
brother-slot-server = Порт BCD
brother-slot-opponent-noise = Шум противника
brother-slot-other = Неизвестный ({ $kind })
brother-server-satellite = Спутниковый сервер LV{ $level }
brother-server-meteor = Метеорный сервер LV{ $level }
brother-server-named = { $server } { $name }
brother-server-satellite-kind = Спутниковый сервер
brother-server-meteor-kind = Метеорный сервер
brother-server-level = Уровень LV{ $level }
brother-field-slot = Тип слота
brother-hint-slot = Тип вставки в слот брата
brother-field-server = Сервер
brother-server-zoom = Развернуть просмотр
brother-server-back = Вернуться в редактор Братов
brother-hint-server = карта Брата предлагает карты из этих 35
brother-field-opponent-noise = Шум противника
brother-hint-opponent-noise = Wi-Fi-противник, которого вы победили; выбор одного копирует его имя, Шум и Белые карты
brother-opponent-noise-pick = Предмет Шума противника
brother-opponent-noise-none = Нет оставшихся Шумов противника (ни одна не сохранена, или все в слотах)
brother-mega-man = Мегаман
brother-back = Вернуться к Братам
brother-field-name = Имя
brother-field-message = Сообщение
brother-field-team = Команда
brother-field-team-logo = Логотип команды
brother-logo-import = Импортировать PNG…
brother-logo-export = Экспортировать PNG…
brother-logo-import-title = Импорт логотипа команды
brother-logo-export-title = Экспорт логотипа команды
brother-logo-bad-file = Не удалось прочитать { $file }: { $error }
brother-logo-bad-size = Размер изображения { $width }x{ $height }. Логотип команды должен быть ровно 40x48.
brother-logo-too-many-colors = Изображение содержит { $count } цветов. Логотип команды может содержать максимум 15 цветов, плюс прозрачный.
brother-logo-export-failed = Не удалось сохранить { $file }: { $error }
brother-logo-own = Ваше изображение
brother-logo-team = Логотип команды { $number }
brother-logo-unknown = Неизвестный ({ $number })
brother-team-bonus = В команде
sf3-brothers-paste-all = Вставить здесь, чтобы скопировать в все слоты Братов
brother-copy = Скопировать профиль
brother-paste = Вставить скопированный профиль здесь
brother-edit = Редактировать этот профиль
sf3-brothers-to-team = Поместить всех Братов в вашу команду
sf3-brothers-to-team-tip = Дает каждому Брату ваше имя команды и ставит галочку «В команде». Порт BCD и Шум противника остаются вне команды
sf3-brothers-to-team-done = Каждый Брат уже находится в вашей команде
sf3-brothers-to-team-no-name = Ваш профиль не имеет названия команды для передачи
brother-team-bonus-tip = Брат считается членом вашей команды, если названия команд совпадают и этот параметр включен
brother-enabled-in-folder = Включен в папке
brother-on-players-team = На команде игрока
sf3-turned-on = Включен
sf3-purposes-turned-on-tip = Параметр карты Цели игры: выключен, не применяется Цель
sf3-player-white-card-turned-on = Белые карты игрока включены
sf3-player-white-card-turned-on-tip = Параметр белых карт игры: выключен, белые карты игрока не отображаются на экране настройки
sf3-noise-cards-turned-on-tip = Параметр карты Шума игры: выключен, не применяются карты Шума и бонусы руки Шума
brother-field-purpose = Цель
brother-field-link-power-shown = Отображаемая сила связи
brother-field-link-power-given = Предоставляемая сила связи
brother-field-ds-wireless = Битвы/победы DS по беспроводному соединению
brother-field-online = Онлайн-битвы/победы
brother-field-online-null = Онлайн несостоявшиеся бои
brother-hint-chars = до { $count } символов
brother-hint-message = два ряда по 16 символов
brother-hint-team-logo = 40×48, 15 цветов и прозрачность
brother-hint-max = от 0 до { $max }
brother-hint-link-power-shown = От 0 до { $max }. Значение выше 1900 игра снижает до 1900.
brother-hint-link-power-stored = от 0 до { $max }; не отображается в игре, так как автоматически пересчитывается игрой
brother-field-link-power-calculated = Расчётная сила связи
brother-hint-link-power-calculated = что рассчитывает игра: братья, бонус команды, NPC-братья и битвы братьев
brother-hint-link-power-given = от 0 до { $max }; настоящие братья дают от 10 до 130
brother-field-noise = Форма Noise
brother-hint-noise-rogue = Рogue Шум не может быть братом в обычных условиях
brother-hint-too-many-servers = Игра позволяет максимум { $max } слотов порта BCD; этот сохраненный файл содержит больше.
brother-hint-rogue-player = С Rogue Шумом, Мега Мэн не может иметь братьев или противников Шума. В игре настоящий брат заставляет его сбросить Rogue в предыдущую форму.
brother-hint-noise-none = Мега Мэн всегда имеет форму Шума, как только получает изменение Шума (глава 4)
brother-field-version = Версия игры
brother-hint-version = версия игры, в которой играет Брат
brother-version-black-ace = Черный Валет
brother-version-red-joker = Красный Валет
noise-form-none = Нет Шума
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
brother-flavor = Профиль
brother-field-fav-card = Любимая боевая карта
brother-field-fav-boss = Любимый босс
brother-field-weakness = Слабость
brother-field-hometown = Родной город
brother-field-fav-sport = Любимый вид спорта
brother-field-one-liner = Короткая фраза
brother-field-disliked-food = Нелюбимая еда
brother-field-fav-game = Любимая игра
brother-hint-weakness = Пустое показывает дефолтный шум
brother-hint-not-shown = Не отображается в игре
# Star Force 3: the Purpose Card, the profiles' Purposes in their order.
save-tab-purpose = Карта назначения
purpose-compact-images = Компактные изображения
purpose-edit-purposes = Назначения
purpose-edit-count = Назначено { $count } / { $limit }
purpose-edit-fill-tip = Подсказка: щелчок правой кнопкой мыши по Назначению заполняет все пустые слоты этим Назначением
purpose-order-tip = Назначения применяются сверху вниз, накладывающие эффекты не стекаются, и эффекты ниже переопределяют эффекты выше
purpose-none = Нет назначения
purpose-off-team = Не на вашей команде: это Назначение не применяется
purpose-off-team-short = Не на вашей команде
purpose-cannot-add-full = Нельзя добавить: у всех профилей на карте есть Назначение
purpose-not-on-card = Не на карте Назначения: игра не отображает его, и его Назначение не считается
purpose-not-on-card-short = Не на карте
purpose-put-back = Вернуть на карту Назначения (последнее место)
purpose-0 = Мастер финального удара
purpose-1 = Мастер огня
purpose-2 = Мастер воды
purpose-3 = Мастер электричества
purpose-4 = Мастер дерева
purpose-5 = Мастер меча
purpose-6 = Мастер разрушения
purpose-7 = Мастер защиты
purpose-8 = Мастер паралича
purpose-9 = Мастер финального удара
purpose-effect-0 = Нормальные карты 3+ звезд атаки, Мад Вулкан CS
purpose-effect-1 = Огневые карты 3+ звезд атаки, Мех Флэйм CS
purpose-effect-2 = Водные карты 3+ звезд атаки, Ледяная панель (все панели противника)
purpose-effect-3 = Электрические карты 3+ звезд атаки, ГНулл панель (все панели противника)
purpose-effect-4 = Деревянные карты 3+ звезд атаки, Травяная панель (все панели)
purpose-effect-5 = Мечевые карты 3+ звезд атаки, Супер Барьер
purpose-effect-6 = Карты разрушения 3+ звезд атаки, Бурлящий Арм CS
purpose-effect-7 = Финальный ход +1, Святая панель (своя строка), Аура
purpose-effect-8 = Плазменный разброс CS, Панель паралича (все панели противника)
purpose-effect-9 = Финальный ход +2, Уровень доступа +1, Канон CS
# Star Force 3: each profile's White Card set, four Standard cards.
save-tab-white-cards = Белые карты
save-tab-brother-folders = Папки братьев
white-cards-none = Нет белых карт
white-cards-fallback = Если слот брата содержит недействительные или отсутствующие белые карты, игра использует эти карты по умолчанию.
white-cards-edit-profiles = Профили
white-cards-edit-search = Поиск названий карт или номеров наборов
white-cards-sort-hex = Сортировка по шестнадцатеричному коду
white-cards-sort-name = Сортировка по имени
white-cards-fill-tip = Совет: щелчок правой кнопкой мыши по набору белых карт или по набору профиля заполняет все пустые слоты этим набором
white-cards-cannot-add-full = Нельзя добавить: все профили уже имеют набор белых карт
purpose-bonuses = Бонусы
purpose-bonuses-none = Нет бонусов
purpose-bonus-finalize-turns = Финальный ход +{ $count }
purpose-bonus-access-lv = Уровень доступа +{ $count }
purpose-bonus-attack-stars = { $kind } Атакующие звёзды +{ $count }
purpose-stars-normal = Нормальный
purpose-stars-fire = Огонь
purpose-stars-aqua = Вода
purpose-stars-elec = Электричество
purpose-stars-wood = Дерево
purpose-stars-sword = Меч
purpose-stars-break = Разрушение
purpose-bonus-cannon-cs = Пушка CS
purpose-bonus-mad-vulcan-cs = Безумная Вулкана CS
purpose-bonus-mech-flame-cs = Механический Огонь CS
purpose-bonus-drill-arm-cs = Бурильная Рука CS
purpose-bonus-plasma-spread-cs = Плазменное Распространение CS
purpose-bonus-super-barrier = Сверхбарьер
purpose-bonus-aura = Аура
purpose-bonus-grass-panel = Травяной Панель (все панели)
purpose-bonus-ice-panel = Ледяной Панель (все панели противника)
purpose-bonus-gnull-panel = ГНулл Панель (все панели противника)
purpose-bonus-holy-panel = Святой Панель (своя строка)
purpose-bonus-paralyze-panel = Оглушение Панель (все панели противника)
brother-logo-default-filename = Логотип команды
brother-logo-error-picture-size = Некорректный размер изображения
