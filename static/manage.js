// DOM elements
const parties = document.querySelector("div#parties");
const main = document.querySelector("main");
const addPartyBtn = document.getElementById('add-party-btn');
const toastContainer = document.getElementById('toast-container');
const guests = document.querySelector("div#guests");
const addNewGuestBtn = document.getElementById('add-new-guest-btn');

// Toast notification utility
function showToast(message, type = 'info', duration = 4000) {
    const toastElement = templateToast.content.cloneNode(true);
    const toast = toastElement.querySelector('.toast');
    const messageSpan = toastElement.querySelector('.toast-message');
    const closeButton = toastElement.querySelector('.toast-close');

    messageSpan.textContent = message;
    toast.classList.add(type);
    toastContainer.appendChild(toastElement);
    setTimeout(() => toast.classList.add('show'), 100);

    const hideToast = () => {
        toast.classList.remove('show');
        setTimeout(() => {
            if (toast.parentNode) toast.parentNode.removeChild(toast);
        }, 300);
    };

    closeButton.addEventListener('click', hideToast);
    setTimeout(hideToast, duration);
}

// Templates
const templateError = document.querySelector("template#error");
const templatePartyLi = document.querySelector("template#party-li");
const templateEditParty = document.querySelector("template#edit-party");
const templateGuest = document.querySelector("template#guest");
const templateInvitationBlock = document.querySelector("template#invitation-block");
const templateModal = document.querySelector("template#add-guest-modal");
const templateGuestItem = document.querySelector("template#modal-guest-item");
const templateToast = document.querySelector("template#toast");
const templateEmptyState = document.querySelector("template#empty-state");
const templateGuestLi = document.querySelector("template#guest-li");
const templateEditGuest = document.querySelector("template#edit-guest");

// Global variables for modal and guest data
let currentPartyId = null;
let allGuests = [];
let currentPartyGuests = [];
let hasRsvpBlock = false;
let activePartyId = null;
let activePartyGuests = [];
let secretSantaManagementInitialized = false;

let blockOrder = [];

function initializeBlockEditor(container, blocks) {
    container.innerHTML = '';
    blockOrder = [];

    // Check if any block is an attendance block
    hasRsvpBlock = blocks.some(block => block.template === 'attendance');

    addInsertionPoint(container, 0);

    blocks.forEach((blockData) => {
        // Use existing block ID if available, otherwise generate a new one
        const blockId = blockData.id || generateBlockId();
        blockOrder.push(blockId);

        const blockElement = createInvitationBlock(blockId, blockData);
        container.appendChild(blockElement);

        addInsertionPoint(container, blockOrder.length);
    });

    initializeDragAndDrop(container);
}

function createInvitationBlock(blockId, blockData = {}) {
    const blockElement = templateInvitationBlock.content.cloneNode(true);
    const blockDiv = blockElement.querySelector('.invitation-block');

    blockDiv.setAttribute('data-block-id', blockId);
    blockDiv.draggable = true;

    const typeSelect = blockElement.querySelector('.block-type-select');
    const contentTextarea = blockElement.querySelector('textarea');
    const optionsInput = blockElement.querySelector('#options');
    const attendanceOptionsDiv = blockElement.querySelector('.attendance-options');
    const attendanceOption1 = blockElement.querySelector('.attendance-option-1');
    const attendanceOption2 = blockElement.querySelector('.attendance-option-2');
    const attendanceOption3 = blockElement.querySelector('.attendance-option-3');
    const visibilitySelect = blockElement.querySelector('select[name="visibility"]');
    const heatmapConfig = blockElement.querySelector('.appointment-heatmap-config');

    let template = blockData.template || 'p';
    if (!['h1', 'h2', 'h3', 'p', 'code', 'attendance', 'secret_santa', 'appointment_heatmap', 'single_choice', 'multiple_choice', 'text_input', 'number_input', 'calendar'].includes(template)) {
        try {
            const legacyConfig = JSON.parse(blockData.content || '{}');
            if (Array.isArray(legacyConfig.days) && legacyConfig.start && legacyConfig.end) {
                template = 'appointment_heatmap';
            }
        } catch (_) { }
    }
    typeSelect.value = template;

    // Handle content based on block type
    if (['single_choice', 'multiple_choice', 'text_input', 'number_input', 'attendance'].includes(template)) {
        // For question types, parse JSON content
        try {
            const questionData = JSON.parse(blockData.content || '{}');
            contentTextarea.value = questionData.label || '';
            if (questionData.options && Array.isArray(questionData.options)) {
                if (template === 'attendance') {
                    // For attendance, populate three separate inputs
                    attendanceOption1.value = questionData.options[0] || '';
                    attendanceOption2.value = questionData.options[1] || '';
                    attendanceOption3.value = questionData.options[2] || '';
                } else {
                    optionsInput.value = questionData.options.join(', ');
                }
            }
            visibilitySelect.value = questionData.public ? 'public' : 'private';
        } catch (e) {
            // Fallback for old format or invalid JSON
            contentTextarea.value = blockData.content || '';
            if (blockData.options) optionsInput.value = blockData.options;
            if (blockData.visibility) visibilitySelect.value = blockData.visibility;
        }
    } else if (template === 'appointment_heatmap') {
        const config = parseHeatmapConfig(blockData.content);
        contentTextarea.value = config.label;
        visibilitySelect.value = config.public ? 'public' : 'private';
        initializeHeatmapConfig(heatmapConfig, config);
    } else {
        // For non-question blocks, use content directly
        contentTextarea.value = blockData.content || '';
    }

    typeSelect.addEventListener('change', (e) => {
        updateBlockVisibility(blockDiv, e.target.value);
        updateAttendanceAvailability();
        updateSecretSantaVisibility();
        if (e.target.value === 'appointment_heatmap') {
            visibilitySelect.value = 'public';
            initializeHeatmapConfig(heatmapConfig, parseHeatmapConfig());
        }
        if (e.target.value === 'secret_santa' && !secretSantaManagementInitialized && activePartyId) {
            setupSecretSanta(activePartyId, document, [{ template: 'secret_santa' }]);
        }
    });

    const deleteBtn = blockElement.querySelector('.block-delete');
    deleteBtn.addEventListener('click', () => deleteBlock(blockId));

    updateBlockVisibility(blockDiv, typeSelect.value);
    updateAttendanceAvailability();

    return blockElement;
}

function updateBlockVisibility(blockDiv, blockType) {
    const optionsInput = blockDiv.querySelector('#options');
    const attendanceOptionsDiv = blockDiv.querySelector('.attendance-options');
    const visibilitySelect = blockDiv.querySelector('select[name="visibility"]');
    const contentTextarea = blockDiv.querySelector('textarea');
    const secretSantaPreview = blockDiv.querySelector('.secret-santa-preview');
    const heatmapConfig = blockDiv.querySelector('.appointment-heatmap-config');

    // Show attendance options only for attendance type
    if (attendanceOptionsDiv) {
        attendanceOptionsDiv.style.display = blockType === 'attendance' ? 'block' : 'none';
    }

    // Show regular options input for single/multiple choice (but not attendance)
    const isChoiceQuestion = ['single_choice', 'multiple_choice'].includes(blockType);
    optionsInput.style.display = isChoiceQuestion ? 'block' : 'none';

    const isQuestion = ['single_choice', 'multiple_choice', 'text_input', 'number_input', 'attendance', 'appointment_heatmap'].includes(blockType);
    visibilitySelect.style.display = isQuestion ? 'block' : 'none';
    
    // Hide textarea for calendar block (it doesn't need content)
    if (contentTextarea) {
        contentTextarea.style.display = ['calendar', 'secret_santa'].includes(blockType) ? 'none' : 'block';
    }
    if (secretSantaPreview) {
        secretSantaPreview.style.display = blockType === 'secret_santa' ? 'block' : 'none';
    }
    if (heatmapConfig) {
        heatmapConfig.style.display = blockType === 'appointment_heatmap' ? 'block' : 'none';
    }
}

function updateSecretSantaVisibility() {
    const management = document.querySelector('#secret-santa-management');
    if (!management) return;
    const enabled = Array.from(document.querySelectorAll('.block-type-select'))
        .some(select => select.value === 'secret_santa');
    management.style.display = enabled ? '' : 'none';
}

function updateAttendanceAvailability() {
    // Check if any block currently has attendance type
    const hasAttendance = Array.from(document.querySelectorAll('.block-type-select')).some(
        select => select.value === 'attendance'
    );
    
    // Update global flag
    hasRsvpBlock = hasAttendance;
    
    // Disable/enable attendance option in all block type selects
    document.querySelectorAll('.block-type-select').forEach(select => {
        const attendanceOption = Array.from(select.options).find(opt => opt.value === 'attendance');
        if (attendanceOption) {
            // Disable if there's an attendance block and this select isn't set to attendance
            attendanceOption.disabled = hasAttendance && select.value !== 'attendance';
        }
    });
}

function addInsertionPoint(container, position) {
    const insertionElement = document.querySelector('template#block-insertion-point').content.cloneNode(true);
    const insertionDiv = insertionElement.querySelector('.block-insertion-point');
    const addButton = insertionElement.querySelector('.add-block-here');

    addButton.addEventListener('click', () => {
        insertBlockAtPosition(position);
    });

    container.appendChild(insertionElement);
}

function addInvitationBlock() {
    insertBlockAtPosition(blockOrder.length);
}

function insertBlockAtPosition(position) {
    const blockId = generateBlockId();
    blockOrder.splice(position, 0, blockId);

    const container = document.querySelector('div#invitation-blocks');
    rebuildBlockEditor(container);

    setTimeout(() => {
        const newBlock = container.querySelector(`[data-block-id="${blockId}"]`);
        if (newBlock) {
            const textarea = newBlock.querySelector('textarea');
            textarea?.focus();
        }
    }, 100);
}

function deleteBlock(blockId) {
    if (confirm('Are you sure you want to delete this block?')) {
        const index = blockOrder.indexOf(blockId);
        if (index > -1) {
            blockOrder.splice(index, 1);
        }

        const container = document.querySelector('div#invitation-blocks');
        rebuildBlockEditor(container);

        showToast('Block deleted', 'success');
    }
}

function rebuildBlockEditor(container) {
    const existingBlocks = {};

    container.querySelectorAll('.invitation-block').forEach(block => {
        const blockId = block.getAttribute('data-block-id');
        if (blockId) {
            existingBlocks[blockId] = getBlockData(block);
        }
    });

    container.innerHTML = '';
    addInsertionPoint(container, 0);

    blockOrder.forEach((blockId, index) => {
        const blockData = existingBlocks[blockId] || {};
        const blockElement = createInvitationBlock(blockId, blockData);
        container.appendChild(blockElement);
        addInsertionPoint(container, index + 1);
    });
    
    updateAttendanceAvailability();
}

function getBlockData(blockElement) {
    const typeSelect = blockElement.querySelector('.block-type-select');
    const contentTextarea = blockElement.querySelector('textarea');
    const optionsInput = blockElement.querySelector('#options');
    const attendanceOption1 = blockElement.querySelector('.attendance-option-1');
    const attendanceOption2 = blockElement.querySelector('.attendance-option-2');
    const attendanceOption3 = blockElement.querySelector('.attendance-option-3');
    const visibilitySelect = blockElement.querySelector('select[name="visibility"]');

    const template = typeSelect?.value || 'p';
    const rawContent = contentTextarea?.value || '';
    const rawOptions = optionsInput?.value || '';
    const visibility = visibilitySelect?.value || 'private';

    if (['single_choice', 'multiple_choice', 'text_input', 'number_input', 'attendance'].includes(template)) {
        const questionData = {
            label: rawContent,
            public: visibility === 'public'
        };

        if (template === 'attendance') {
            // For attendance, get values from three separate inputs
            const opt1 = attendanceOption1?.value.trim() || 'Yes';
            const opt2 = attendanceOption2?.value.trim() || 'Maybe';
            const opt3 = attendanceOption3?.value.trim() || 'No';
            questionData.options = [opt1, opt2, opt3];
        } else if (['single_choice', 'multiple_choice'].includes(template) && rawOptions) {
            questionData.options = rawOptions.split(',').map(opt => opt.trim()).filter(opt => opt);
        }

        return {
            template: template,
            content: JSON.stringify(questionData)
        };
    } else if (template === 'secret_santa') {
        return {
            template: template,
            content: JSON.stringify({ label: 'Secret Santa' })
        };
    } else if (template === 'appointment_heatmap') {
        const configElement = blockElement.querySelector('.appointment-heatmap-config');
        const days = Array.from(configElement.querySelectorAll('.heatmap-day-row')).map(row => ({
            date: row.querySelector('.heatmap-day-date').value,
            unavailable: row.querySelector('.heatmap-day-unavailable').value
                .split(',').map(interval => interval.trim()).filter(Boolean)
        })).filter(day => day.date);
        return {
            template: template,
            content: JSON.stringify({
                label: rawContent,
                public: visibility === 'public',
                start: configElement.querySelector('.heatmap-start').value,
                end: configElement.querySelector('.heatmap-end').value,
                days
            })
        };
    } else {
        return {
            template: template,
            content: rawContent
        };
    }
}

function initializeDragAndDrop(container) {
    let draggedElement = null;
    let draggedBlockId = null;

    container.addEventListener('dragstart', (e) => {
        if (e.target.classList.contains('invitation-block')) {
            draggedElement = e.target;
            draggedBlockId = e.target.getAttribute('data-block-id');
            e.target.classList.add('dragging');
            e.dataTransfer.effectAllowed = 'move';
        }
    });

    container.addEventListener('dragend', (e) => {
        if (e.target.classList.contains('invitation-block')) {
            e.target.classList.remove('dragging');
            draggedElement = null;
            draggedBlockId = null;
        }
    });

    container.addEventListener('dragover', (e) => {
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
    });

    container.addEventListener('drop', (e) => {
        e.preventDefault();

        if (!draggedBlockId) return;

        const dropTarget = e.target.closest('.invitation-block');
        if (dropTarget && dropTarget !== draggedElement) {
            const dropBlockId = dropTarget.getAttribute('data-block-id');
            reorderBlocks(draggedBlockId, dropBlockId);
        }
    });
}

function reorderBlocks(draggedBlockId, targetBlockId) {
    const draggedIndex = blockOrder.indexOf(draggedBlockId);
    const targetIndex = blockOrder.indexOf(targetBlockId);

    if (draggedIndex === -1 || targetIndex === -1) return;

    blockOrder.splice(draggedIndex, 1);

    const newTargetIndex = draggedIndex < targetIndex ? targetIndex : targetIndex + 1;
    blockOrder.splice(newTargetIndex, 0, draggedBlockId);

    const container = document.querySelector('div#invitation-blocks');
    rebuildBlockEditor(container);

    showToast('Block moved', 'success');
}

async function setupSecretSanta(partyId, fragment, blocks) {
    const management = fragment.querySelector('#secret-santa-management');
    const status = fragment.querySelector('#secret-santa-status');
    const container = fragment.querySelector('#secret-santa-assignments');
    const shuffleButton = fragment.querySelector('#shuffle-secret-santa-btn');
    const enabled = blocks.some(block => block.template === 'secret_santa');
    if (!enabled) {
        management.style.display = 'none';
        return;
    }
    secretSantaManagementInitialized = true;
    const load = async () => {
        const response = await fetch(`/api/parties/${partyId}/secret-santa`);
        if (!response.ok) throw new Error('Failed to load assignments');
        const assignments = await response.json();
        const participatingGuests = assignments.filter(assignment => assignment.participating);
        container.innerHTML = '';
        assignments.forEach(assignment => {
            const participating = assignment.participating;
            const row = document.createElement('div');
            row.className = 'secret-santa-assignment';
            row.classList.toggle('excluded', !participating);
            const giver = document.createElement('label');
            giver.textContent = assignment.giver_name;
            const details = document.createElement('div');
            details.className = 'secret-santa-assignment-details';
            const select = document.createElement('select');
            const unassigned = document.createElement('option');
            unassigned.value = '';
            unassigned.textContent = 'Not assigned';
            select.appendChild(unassigned);
            participatingGuests
                .filter(guest => guest.giver_id !== assignment.giver_id)
                .forEach(guest => {
                    const option = document.createElement('option');
                    option.value = guest.giver_id;
                    option.textContent = guest.giver_name;
                    select.appendChild(option);
                });
            select.value = assignment.receiver_id || '';
            details.append(select);
            details.hidden = true;
            const show = document.createElement('button');
            show.type = 'button';
            show.title = 'Show assignment';
            show.setAttribute('aria-label', 'Show assignment');
            const showIcon = document.createElement('img');
            showIcon.src = '/static/eye-off.svg';
            showIcon.alt = 'Show assignment';
            show.appendChild(showIcon);
            show.disabled = !participating;
            show.addEventListener('click', () => {
                details.hidden = !details.hidden;
                showIcon.src = details.hidden ? '/static/eye-off.svg' : '/static/eye.svg';
                show.title = details.hidden ? 'Show assignment' : 'Hide assignment';
                show.setAttribute('aria-label', details.hidden ? 'Show assignment' : 'Hide assignment');
            });
            const save = document.createElement('button');
            save.type = 'button';
            save.title = 'Save assignment';
            save.setAttribute('aria-label', 'Save assignment');
            const saveIcon = document.createElement('img');
            saveIcon.src = '/static/save.svg';
            saveIcon.alt = 'Save assignment';
            save.appendChild(saveIcon);
            save.disabled = !participating;
            save.addEventListener('click', async () => {
                const save = await fetch(`/api/parties/${partyId}/secret-santa/assignments`, {
                    method: 'PUT', headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify({giver_id: assignment.giver_id, receiver_id: select.value})
                });
                if (save.ok) showToast('Assignment saved', 'success');
                else showToast((await save.json()).error || 'Failed to save assignment', 'error');
            });
            const participation = document.createElement('button');
            participation.type = 'button';
            participation.className = 'secret-santa-participation';
            participation.textContent = participating ? '🚫' : '✅';
            const isGerman = document.documentElement.lang === 'de';
            participation.title = participating
                ? (isGerman ? 'Vom Wichteln ausschließen' : 'Exclude from Secret Santa')
                : (isGerman ? 'Wieder teilnehmen lassen' : 'Include in Secret Santa');
            participation.setAttribute('aria-label', participation.title);
            participation.addEventListener('click', async () => {
                const response = await fetch(`/api/parties/${partyId}/secret-santa/participation/${assignment.giver_id}`, {
                    method: 'PUT',
                    headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify({participating: !participating})
                });
                if (response.ok) {
                    showToast(isGerman ? 'Teilnahme aktualisiert' : 'Participation updated', 'success');
                    await load();
                } else {
                    showToast((await response.json()).error || 'Failed to update participation', 'error');
                }
            });
            row.append(giver, details, show, save, participation);
            container.appendChild(row);
        });
        status.textContent = '';
    };
    shuffleButton.addEventListener('click', async () => {
        const response = await fetch(`/api/parties/${partyId}/secret-santa/shuffle`, {method: 'POST'});
        if (response.ok) { showToast('Assignments shuffled', 'success'); await load(); }
        else showToast((await response.json()).error || 'Failed to shuffle assignments', 'error');
    });
    try { await load(); } catch (_) { status.textContent = 'Failed to load assignments.'; }
}

function parseHeatmapConfig(content) {
    try {
        const config = typeof content === 'string' ? JSON.parse(content || '{}') : content;
        return {
            label: config.label || '',
            public: config.public !== false,
            start: config.start || '08:00',
            end: config.end || '18:00',
            days: Array.isArray(config.days) ? config.days : []
        };
    } catch (_) {
        return { label: '', public: true, start: '08:00', end: '18:00', days: [] };
    }
}

function initializeHeatmapConfig(configElement, config) {
    if (!configElement) return;
    configElement.querySelector('.heatmap-start').value = config.start;
    configElement.querySelector('.heatmap-end').value = config.end;
    const daysElement = configElement.querySelector('.heatmap-days');
    daysElement.innerHTML = '';

    const addDay = (day = {}) => {
        const row = document.createElement('div');
        row.className = 'heatmap-day-row';
        const date = document.createElement('input');
        date.type = 'date';
        date.className = 'heatmap-day-date';
        date.value = day.date || '';
        date.setAttribute('aria-label', 'Day');
        const unavailable = document.createElement('input');
        unavailable.type = 'text';
        unavailable.className = 'heatmap-day-unavailable';
        unavailable.placeholder = 'Unavailable: 12:00-13:00, 16:00-16:30';
        unavailable.value = Array.isArray(day.unavailable) ? day.unavailable.join(', ') : (day.unavailable || '');
        const remove = document.createElement('button');
        remove.type = 'button';
        remove.className = 'heatmap-remove-day';
        remove.textContent = 'Remove';
        remove.addEventListener('click', () => row.remove());
        row.append(date, unavailable, remove);
        daysElement.appendChild(row);
    };

    config.days.forEach(addDay);
    if (config.days.length === 0) addDay();
    configElement.querySelector('.heatmap-add-day').addEventListener('click', () => addDay());
}

async function renderParty(partyId) {
    try {
        const response = await fetch(`/api/parties/${partyId}`);
        if (!response.ok) throw new Error('Failed to load party');
        const partyDetails = await response.json();
        activePartyId = partyId;
        activePartyGuests = partyDetails.guests;
        secretSantaManagementInitialized = false;

        main.innerHTML = "";
        const p = templateEditParty.content.cloneNode(true);

        const nameInput = p.querySelector("input#party-name-input");
        const dateInput = p.querySelector("input#party-date-input");
        const durationInput = p.querySelector("input#party-duration-input");
        const locationInput = p.querySelector("input#party-location-input");
        const respondUntilInput = p.querySelector("input#party-respond-until-input");
        const maxGuestsInput = p.querySelector("input#party-max-guests-input");
        const publicLinkContainer = p.querySelector("#public-link-container");
        const frozenInput = p.querySelector("input#party-frozen-input");
        const publicInput = p.querySelector("input#party-public-input");
        const themeInput = p.querySelector("#party-theme-input");
        const colorwashControls = p.querySelector("#party-colorwash-controls");
        const colorAInput = p.querySelector("#party-color-a-input");
        const colorBInput = p.querySelector("#party-color-b-input");

        nameInput.value = partyDetails.name;
        const theme = partyDetails.theme || {kind: 'colorwash', color_a: '#667eea', color_b: '#764ba2'};
        themeInput.value = theme.kind;
        colorAInput.value = theme.color_a;
        colorBInput.value = theme.color_b;
        const toggleColorwashControls = () => {
            colorwashControls.hidden = themeInput.value !== 'colorwash';
        };
        themeInput.addEventListener('change', toggleColorwashControls);
        toggleColorwashControls();
        ['a', 'b'].forEach(color => {
            const preset = p.querySelector(`#party-color-${color}-preset`);
            const input = p.querySelector(`#party-color-${color}-input`);
            preset.addEventListener('change', () => {
                if (preset.value) input.value = preset.value;
            });
        });
        dateInput.value = partyDetails.date || '';
        durationInput.value = partyDetails.duration || 0;
        locationInput.value = partyDetails.location || '';
        respondUntilInput.value = partyDetails.respond_until || '';
        maxGuestsInput.value = partyDetails.max_guests || 0;
        frozenInput.checked = partyDetails.frozen || false;
        publicInput.checked = partyDetails.public || false;

        // Show/hide public link button based on public checkbox
        const togglePublicLink = () => {
            if (publicLinkContainer) {
                publicLinkContainer.style.display = publicInput.checked ? 'block' : 'none';
            }
        };
        togglePublicLink();
        publicInput.addEventListener('change', togglePublicLink);

        // Copy public link button handler
        const copyPublicLinkBtn = p.querySelector("#copy-public-link-btn");
        if (copyPublicLinkBtn) {
            copyPublicLinkBtn.addEventListener('click', async (e) => {
                e.preventDefault();
                const publicUrl = `${window.location.origin}/${partyId}`;
                
                try {
                    await navigator.clipboard.writeText(publicUrl);
                    showToast('Public link copied to clipboard!', 'success');
                } catch (err) {
                    console.error('Failed to copy to clipboard:', err);
                    const textArea = document.createElement('textarea');
                    textArea.value = publicUrl;
                    document.body.appendChild(textArea);
                    textArea.select();
                    try {
                        document.execCommand('copy');
                        showToast('Public link copied to clipboard!', 'success');
                    } catch (fallbackErr) {
                        console.error('Fallback copy failed:', fallbackErr);
                        showToast('Failed to copy public link', 'error');
                    }
                    document.body.removeChild(textArea);
                }
            });
        }

        p.querySelector("#save-party-btn").addEventListener('click', () => saveParty(partyId));
        p.querySelector("#delete-party-btn").addEventListener('click', () => deleteParty(partyId));
        p.querySelector("#add-guest-btn").addEventListener('click', () => showAddGuestModal(partyId));
        p.querySelector("#add-block-btn").addEventListener('click', () => addInvitationBlock());

        p.querySelector("#party-guests-heading").textContent += ` (${partyDetails.guests.length})`;

        // Setup character counter for changelog
        const changelogInput = p.querySelector("textarea#party-changelog-input");
        const charCount = p.querySelector("#changelog-char-count");
        if (changelogInput && charCount) {
            changelogInput.addEventListener('input', () => {
                charCount.textContent = changelogInput.value.length;
            });
        }

        const guestsContainer = p.querySelector("div#guests");
        partyDetails.guests.forEach(guest => {
            const guestElement = templateGuest.content.cloneNode(true);
            const guestDiv = guestElement.querySelector(".guest-item");

            const guestNameElement = guestElement.querySelector("span#guest-name");
            guestNameElement.textContent = `${guest.first} ${guest.last}`.trim() || 'Unnamed Guest';
            
            // Add selfcreated badge if applicable
            if (guest.selfcreated) {
                const badge = document.createElement('span');
                badge.style.cssText = 'margin-left: 8px; padding: 2px 6px; background-color: #4CAF50; color: white; border-radius: 3px; font-size: 0.7em; font-weight: normal;';
                badge.textContent = '✓ Self';
                guestNameElement.appendChild(badge);
            }

            const organizerButton = guestElement.querySelector("button#guest-organizer");
            const chevronUp = organizerButton.querySelector('#guest-promote');
            const chevronDown = organizerButton.querySelector('#guest-demote');

            chevronUp.style.display = guest.organizer ? 'none' : 'inline';
            chevronDown.style.display = guest.organizer ? 'inline' : 'none';

            guestElement.querySelector("button#guest-remove").addEventListener('click', async (e) => {
                e.preventDefault();
                e.stopPropagation();

                const response = await fetch(`/api/parties/${partyId}/guests/${guest.id}`, {
                    method: 'DELETE',
                    credentials: 'same-origin'
                });

                if (response.ok) {
                    renderParty(partyId);
                } else {
                    console.error('Failed to remove guest:', await response.json());
                }
            });

            organizerButton.addEventListener('click', async (e) => {
                e.preventDefault();
                e.stopPropagation();

                const action = guest.organizer ? 'demote' : 'promote';
                const response = await fetch(`/api/parties/${partyId}/guests/${guest.id}/organizer`, {
                    method: guest.organizer ? 'DELETE' : 'PUT',
                    credentials: 'same-origin'
                });

                if (response.ok) {
                    renderParty(partyId);
                } else {
                    console.error(`Failed to ${action} guest:`, await response.json());
                }
            });

            guestElement.querySelector("button#guest-copy-invitation").addEventListener('click', async (e) => {
                e.preventDefault();
                e.stopPropagation();

                const invitationUrl = `${window.location.origin}/${guest.invitation_id}`;

                try {
                    await navigator.clipboard.writeText(invitationUrl);
                    showToast(`Invitation link copied to clipboard!`, 'success');
                } catch (err) {
                    console.error('Failed to copy to clipboard:', err);
                    const textArea = document.createElement('textarea');
                    textArea.value = invitationUrl;
                    document.body.appendChild(textArea);
                    textArea.select();
                    try {
                        document.execCommand('copy');
                        showToast('Invitation link copied to clipboard!', 'success');
                    } catch (fallbackErr) {
                        console.error('Fallback copy failed:', fallbackErr);
                        showToast('Failed to copy invitation link', 'error');
                    }
                    document.body.removeChild(textArea);
                }
            });

            guestsContainer.appendChild(guestElement);
        });

        const invitationBlocksContainer = p.querySelector("div#invitation-blocks");
        const invitationBlocks = Array.isArray(partyDetails.invitation_blocks)
            ? partyDetails.invitation_blocks
            : [];

        initializeBlockEditor(invitationBlocksContainer, invitationBlocks);

        main.appendChild(p);
        await setupSecretSanta(partyId, main, invitationBlocks);
    } catch (error) {
        console.error('Error rendering party:', error);
        main.innerHTML = "";
        main.appendChild(templateError.content.cloneNode(true));
    }
}

async function renderParties() {
    try {
        const response = await fetch('/api/parties');
        if (!response.ok) throw new Error('Failed to load parties');
        const myParties = await response.json();

        parties.innerHTML = "";

        myParties.forEach(party => {
            const pl = templatePartyLi.content.cloneNode(true);
            const nameBtn = pl.querySelector("button#party-name");
            nameBtn.textContent = party.name;
            nameBtn.addEventListener("click", () => renderParty(party.id));
            parties.appendChild(pl);
        });
    } catch (error) {
        console.error('Error loading parties:', error);
        parties.innerHTML = "";
        parties.appendChild(templateError.content.cloneNode(true));
    }
}

function setupCollapsibleSections() {
    const partiesSection = document.querySelector('aside section:first-child');
    const guestsSection = document.querySelector('aside section:last-child');

    const partiesCollapseBtn = document.getElementById('parties-collapse');
    const partiesExpandBtn = document.getElementById('parties-expand');
    const guestsCollapseBtn = document.getElementById('guests-collapse');
    const guestsExpandBtn = document.getElementById('guests-expand');

    partiesCollapseBtn?.addEventListener('click', () => partiesSection.classList.add('collapsed'));
    partiesExpandBtn?.addEventListener('click', () => partiesSection.classList.remove('collapsed'));
    guestsCollapseBtn?.addEventListener('click', () => guestsSection.classList.add('collapsed'));
    guestsExpandBtn?.addEventListener('click', () => guestsSection.classList.remove('collapsed'));
}

async function showAddGuestModal(partyId) {
    currentPartyId = partyId;

    try {
        const response = await fetch('/api/guests');
        if (!response.ok) throw new Error('Failed to fetch guests');
        allGuests = await response.json();

        const partyResponse = await fetch(`/api/parties/${partyId}`);
        if (!partyResponse.ok) throw new Error('Failed to fetch party details');
        const partyDetails = await partyResponse.json();
        currentPartyGuests = partyDetails.guests.map(guest => guest.id);

        const modal = createAddGuestModal();
        document.body.appendChild(modal);

        populateGuestList();
        setupGuestSearch();

    } catch (error) {
        console.error('Error showing add guest modal:', error);
        showToast('Error loading guests. Please try again.', 'error');
    }
}

function createAddGuestModal() {
    const templateModal = document.querySelector("template#add-guest-modal");
    const modal = templateModal.content.cloneNode(true);
    const modalOverlay = modal.querySelector(".modal-overlay");

    modalOverlay.classList.add('show');

    const closeBtn = modal.querySelector(".modal-close");
    const cancelBtn = modal.querySelector(".btn-cancel");

    closeBtn.addEventListener('click', closeAddGuestModal);
    cancelBtn.addEventListener('click', closeAddGuestModal);

    modalOverlay.addEventListener('click', (e) => {
        if (e.target === modalOverlay) {
            closeAddGuestModal();
        }
    });

    return modal;
}

function closeAddGuestModal() {
    const modal = document.querySelector(".modal-overlay");
    if (modal) {
        modal.remove();
    }
    currentPartyId = null;
    allGuests = [];
    currentPartyGuests = [];
}

function populateGuestList(filteredGuests = null) {
    const guestList = document.querySelector("#modal-guest-list");
    if (!guestList) return;

    const guestsToShow = filteredGuests || allGuests;

    const availableGuests = guestsToShow.filter(guest => !currentPartyGuests.includes(guest.id));

    guestList.innerHTML = "";

    if (availableGuests.length === 0) {
        const emptyState = document.createElement('div');
        emptyState.className = 'guest-list-empty';
        emptyState.textContent = filteredGuests ? 'No guests found matching your search.' : 'No available guests to add.';
        guestList.appendChild(emptyState);
        return;
    }

    const templateGuestItem = document.querySelector("template#modal-guest-item");

    availableGuests.forEach(guest => {
        const guestItem = templateGuestItem.content.cloneNode(true);
        const guestDiv = guestItem.querySelector(".modal-guest-item");
        const guestName = guestItem.querySelector(".guest-name");
        const addBtn = guestItem.querySelector(".btn-add-guest");

        guestDiv.setAttribute('data-guest-id', guest.id);
        guestName.textContent = `${guest.first} ${guest.last}`.trim() || 'Unnamed Guest';

        addBtn.addEventListener('click', () => addGuestToParty(guest.id, `${guest.first} ${guest.last}`.trim()));

        guestList.appendChild(guestItem);
    });
}

function setupGuestSearch() {
    const searchInput = document.querySelector("#guest-search");
    if (!searchInput) return;

    searchInput.addEventListener('input', (e) => {
        const searchTerm = e.target.value.toLowerCase().trim();

        if (searchTerm === '') {
            populateGuestList();
        } else {
            const filteredGuests = allGuests.filter(guest => {
                const fullName = `${guest.first} ${guest.last}`.toLowerCase();
                return fullName.includes(searchTerm);
            });
            populateGuestList(filteredGuests);
        }
    });
}

async function addGuestToParty(guestId, guestName) {
    try {
        if (document.querySelector('input#party-name-input')) {
            await saveParty(currentPartyId);
        }
        const response = await fetch(`/api/parties/${currentPartyId}/guests/${guestId}`, {
            method: 'POST',
            credentials: 'same-origin'
        });

        if (response.ok) {
            const partyId = currentPartyId;
            closeAddGuestModal();
            renderParty(partyId);
        } else {
            const error = await response.json();
            console.error('Failed to add guest:', error);
            showToast('Failed to add guest: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error adding guest:', error);
        showToast('Error adding guest. Please try again.', 'error');
    }
}

async function saveParty(partyId) {
    try {
        const nameInput = document.querySelector("input#party-name-input");
        const dateInput = document.querySelector("input#party-date-input");
        const durationInput = document.querySelector("input#party-duration-input");
        const locationInput = document.querySelector("input#party-location-input");
        const respondUntilInput = document.querySelector("input#party-respond-until-input");
        const maxGuestsInput = document.querySelector("input#party-max-guests-input");
        const frozenInput = document.querySelector("input#party-frozen-input");
        const publicInput = document.querySelector("input#party-public-input");
        const changelogInput = document.querySelector("textarea#party-changelog-input");
        const themeInput = document.querySelector("#party-theme-input");
        const colorAInput = document.querySelector("#party-color-a-input");
        const colorBInput = document.querySelector("#party-color-b-input");

        if (!nameInput) {
            showToast('Error: Could not find party name input', 'error');
            return;
        }

        const partyName = nameInput.value.trim();
        if (!partyName) {
            showToast('Please enter a party name', 'warning');
            nameInput.focus();
            return;
        }

        const invitationBlocks = [];

        blockOrder.forEach(blockId => {
            const blockElement = document.querySelector(`[data-block-id="${blockId}"]`);
            if (blockElement) {
                const blockData = getBlockData(blockElement);
                blockData.id = blockId;
                invitationBlocks.push(blockData);
            }
        });

        const updateData = {
            name: partyName,
            invitation_blocks: JSON.stringify(invitationBlocks),
            date: dateInput ? dateInput.value : '',
            duration: durationInput ? parseFloat(durationInput.value) || 0 : 0,
            location: locationInput ? locationInput.value.trim() : '',
            respond_until: respondUntilInput ? respondUntilInput.value : '',
            max_guests: maxGuestsInput ? parseInt(maxGuestsInput.value) || 0 : 0,
            frozen: frozenInput ? frozenInput.checked : false,
            public: publicInput ? publicInput.checked : false,
            theme: {
                kind: themeInput ? themeInput.value : 'colorwash',
                color_a: colorAInput ? colorAInput.value.trim() : '#667eea',
                color_b: colorBInput ? colorBInput.value.trim() : '#764ba2'
            },
            changelog: changelogInput ? changelogInput.value.trim() : ''
        };

        const response = await fetch(`/api/parties/${partyId}`, {
            method: 'PUT',
            headers: {
                'Content-Type': 'application/json',
            },
            credentials: 'same-origin',
            body: JSON.stringify(updateData)
        });

        if (response.ok) {
            const _result = await response.json();
            showToast('Party saved successfully!', 'success');
            if (changelogInput) {
                changelogInput.value = '';
            }
            renderParties();
        } else {
            const error = await response.json();
            console.error('Failed to save party:', error);
            showToast('Failed to save party: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error saving party:', error);
        showToast('Error saving party. Please try again.', 'error');
    }
}

async function deleteParty(partyId) {
    const nameInput = document.querySelector("input#party-name-input");
    const partyName = nameInput ? nameInput.value : 'this party';
    const confirmed = confirm(`Are you sure you want to delete "${partyName}"? This action cannot be undone and will remove all guests and invitations.`);

    if (!confirmed) {
        return;
    }

    try {
        const response = await fetch(`/api/parties/${partyId}`, {
            method: 'DELETE',
            credentials: 'same-origin'
        });

        if (response.ok) {
            const result = await response.json();
            showToast('Party deleted successfully!', 'success');
            main.innerHTML = "";
            main.appendChild(templateEmptyState.content.cloneNode(true));
            renderParties();
        } else {
            const error = await response.json();
            console.error('Failed to delete party:', error);
            showToast('Failed to delete party: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error deleting party:', error);
        showToast('Error deleting party. Please try again.', 'error');
    }
}

async function createNewParty() {
    try {
        const response = await fetch('/api/parties', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            credentials: 'same-origin'
        });

        if (response.ok) {
            const result = await response.json();
            renderParties();
            if (result.party_id) {
                renderParty(result.party_id);
            }
        } else {
            const error = await response.json();
            console.error('Failed to create party:', error);
            showToast('Failed to create party: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error creating party:', error);
        showToast('Error creating party. Please try again.', 'error');
    }
}

async function renderGuests() {
    try {
        const response = await fetch('/api/guests');
        if (!response.ok) throw new Error('Failed to load guests');
        const myGuests = await response.json();

        guests.innerHTML = "";

        myGuests.forEach(guest => {
            const gl = templateGuestLi.content.cloneNode(true);
            const nameBtn = gl.querySelector("button#guest-sidebar-name");
            const nameLabel = gl.querySelector(".guest-sidebar-name");
            const notificationStatus = gl.querySelector(".guest-notification-status");
            // Display full name (first + last)
            const displayName = `${guest.first} ${guest.last}`.trim() || 'Unnamed Guest';
            nameLabel.textContent = displayName;
            const isGerman = document.documentElement.lang === 'de';
            const emailLabel = isGerman ? 'E-Mail' : 'Email';
            const pushLabel = isGerman ? 'Push' : 'Push';
            notificationStatus.textContent = `${emailLabel} ${guest.receives_email ? '✓' : '—'} · ${pushLabel} ${guest.receives_push ? '✓' : '—'}`;
            notificationStatus.setAttribute(
                'aria-label',
                `${emailLabel}: ${guest.receives_email ? (isGerman ? 'aktiv' : 'enabled') : (isGerman ? 'inaktiv' : 'disabled')}; ${pushLabel}: ${guest.receives_push ? (isGerman ? 'aktiv' : 'enabled') : (isGerman ? 'inaktiv' : 'disabled')}`
            );
            nameBtn.addEventListener("click", () => renderGuest(guest.id));
            guests.appendChild(gl);
        });
    } catch (error) {
        console.error('Error loading guests:', error);
        guests.innerHTML = "";
        guests.appendChild(templateError.content.cloneNode(true));
    }
}

async function renderGuest(guestId) {
    try {
        const response = await fetch(`/api/guests/${guestId}`);
        if (!response.ok) throw new Error('Failed to load guest');
        const guestDetails = await response.json();

        main.innerHTML = "";
        const g = templateEditGuest.content.cloneNode(true);

        const salutationInput = g.querySelector("input#guest-edit-salutation");
        const firstInput = g.querySelector("input#guest-edit-first");
        const lastInput = g.querySelector("input#guest-edit-last");
        const emailInput = g.querySelector("input#guest-edit-email");
        const languageInput = g.querySelector("select#guest-edit-language");
        const noteTextarea = g.querySelector("textarea#guest-edit-note");
        
        salutationInput.value = guestDetails.salutation || '';
        firstInput.value = guestDetails.first || '';
        lastInput.value = guestDetails.last || '';
        emailInput.value = guestDetails.email || '';
        languageInput.value = guestDetails.language || '';
        noteTextarea.value = guestDetails.note || '';
        const isGerman = document.documentElement.lang === 'de';
        const notificationStatus = g.querySelector("#guest-notification-status");
        notificationStatus.textContent = `${isGerman ? 'Benachrichtigungen' : 'Notifications'}: ${isGerman ? 'E-Mail' : 'Email'} ${guestDetails.receives_email ? '✓' : '—'} · Push ${guestDetails.receives_push ? '✓' : '—'}`;

        // Show selfcreated badge if applicable
        if (guestDetails.selfcreated) {
            const badge = g.querySelector("#guest-selfcreated-badge");
            if (badge) badge.style.display = "inline-block";
        }

        g.querySelector("#save-guest-btn").addEventListener('click', () => saveGuest(guestId));
        g.querySelector("#delete-guest-btn").addEventListener('click', () => deleteGuest(guestId));

        main.appendChild(g);
    } catch (error) {
        console.error('Error rendering guest:', error);
        main.innerHTML = "";
        main.appendChild(templateError.content.cloneNode(true));
    }
}

async function saveGuest(guestId) {
    try {
        const salutationInput = document.querySelector("input#guest-edit-salutation");
        const firstInput = document.querySelector("input#guest-edit-first");
        const lastInput = document.querySelector("input#guest-edit-last");
        const emailInput = document.querySelector("input#guest-edit-email");
        const languageInput = document.querySelector("select#guest-edit-language");
        const noteTextarea = document.querySelector("textarea#guest-edit-note");
        
        if (!firstInput || !lastInput) {
            showToast('Error: Could not find guest input fields', 'error');
            return;
        }

        const firstName = firstInput.value.trim();
        const lastName = lastInput.value.trim();
        
        if (!firstName && !lastName) {
            showToast('Please enter at least a first or last name', 'warning');
            firstInput.focus();
            return;
        }

        const updateData = {
            salutation: salutationInput ? salutationInput.value.trim() : '',
            first: firstName,
            last: lastName,
            email: emailInput ? emailInput.value.trim() : '',
            language: languageInput && languageInput.value ? languageInput.value : null,
            note: noteTextarea ? noteTextarea.value.trim() : ''
        };

        const response = await fetch(`/api/guests/${guestId}`, {
            method: 'PUT',
            headers: {
                'Content-Type': 'application/json',
            },
            credentials: 'same-origin',
            body: JSON.stringify(updateData)
        });

        if (response.ok) {
            showToast('Guest saved successfully!', 'success');
            renderGuests();
        } else {
            const error = await response.json();
            console.error('Failed to save guest:', error);
            showToast('Failed to save guest: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error saving guest:', error);
        showToast('Error saving guest. Please try again.', 'error');
    }
}

async function deleteGuest(guestId) {
    const firstInput = document.querySelector("input#guest-edit-first");
    const lastInput = document.querySelector("input#guest-edit-last");
    const guestName = (firstInput && lastInput) 
        ? `${firstInput.value} ${lastInput.value}`.trim() || 'this guest'
        : 'this guest';
    const confirmed = confirm(`Are you sure you want to delete "${guestName}"? This action cannot be undone and will remove the guest from all parties.`);

    if (!confirmed) {
        return;
    }

    try {
        const response = await fetch(`/api/guests/${guestId}`, {
            method: 'DELETE',
            credentials: 'same-origin'
        });

        if (response.ok) {
            showToast('Guest deleted successfully!', 'success');
            main.innerHTML = "";
            main.appendChild(templateEmptyState.content.cloneNode(true));
            renderGuests();
        } else {
            const error = await response.json();
            console.error('Failed to delete guest:', error);
            showToast('Failed to delete guest: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error deleting guest:', error);
        showToast('Error deleting guest. Please try again.', 'error');
    }
}

async function createNewGuest() {
    try {
        const response = await fetch('/api/guests', {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            credentials: 'same-origin'
        });

        if (response.ok) {
            const result = await response.json();
            renderGuests();
            if (result.guest_id) {
                renderGuest(result.guest_id);
            }
        } else {
            const error = await response.json();
            console.error('Failed to create guest:', error);
            showToast('Failed to create guest: ' + (error.error || 'Unknown error'), 'error');
        }
    } catch (error) {
        console.error('Error creating guest:', error);
        showToast('Error creating guest. Please try again.', 'error');
    }
}

function generateBlockId() {
    // random UUID-like string without external libraries
    return 'block_' + 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, function (c) {
        const r = Math.random() * 16 | 0;
        const v = c === 'x' ? r : (r & 0x3 | 0x8);
        return v.toString(16);
    });
}

if (addPartyBtn) {
    addPartyBtn.addEventListener('click', createNewParty);
}

if (addNewGuestBtn) {
    addNewGuestBtn.addEventListener('click', createNewGuest);
}

// Initialize collapsible sections when the page loads
setupCollapsibleSections();

// Show empty state initially
main.appendChild(templateEmptyState.content.cloneNode(true));

renderParties();
renderGuests();
