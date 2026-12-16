// MVC Architecture for Party Invitation Form

// Helper function to save invitation to localStorage
function saveInvitationToLocalStorage(invitationId, data) {
    try {
        // Get existing invitations
        const invitations = JSON.parse(localStorage.getItem('party_hub_invitations') || '[]');

        // Create invitation entry
        const invitationEntry = {
            invitationId: invitationId,
            name: data.party_name || 'Unnamed Party',
            date: data.party_date || '',
            author: data.author_name || 'Unknown',
            invitee: data.guest_name || 'Unknown'
        };

        // Check if invitation already exists
        const existingIndex = invitations.findIndex(inv => inv.invitationId === invitationId);

        if (existingIndex >= 0) {
            // Update existing invitation
            invitations[existingIndex] = invitationEntry;
        } else {
            // Add new invitation
            invitations.push(invitationEntry);
        }

        // Save back to localStorage
        localStorage.setItem('party_hub_invitations', JSON.stringify(invitations));
    } catch (error) {
        console.error('Error saving invitation to localStorage:', error);
    }
}

// ===== MODEL =====
class InvitationModel {
    constructor() {
        this.answers = new Map();
        this.listeners = new Set();
        this.invitationData = null;
    }

    setAnswer(blockId, value) {
        this.answers.set(blockId, value);
        this.notifyListeners('answerChanged', { blockId, value });
    }

    getAnswer(blockId) {
        return this.answers.get(blockId);
    }

    getAllAnswers() {
        const result = {};
        for (const [blockId, answer] of this.answers) {
            result[blockId] = answer;
        }
        return result;
    }

    setInvitationData(data) {
        this.invitationData = data;
        this.notifyListeners('dataLoaded', data);
    }

    getInvitationData() {
        return this.invitationData;
    }

    getGuestName() {
        return this.invitationData ? this.invitationData.guest_name : '';
    }

    getGuestData() {
        if (!this.invitationData) return { name: '', salutation: '', first: '', last: '', date: '', time: '' };
        return {
            name: this.invitationData.guest_name || '',
            salutation: this.invitationData.guest_salutation || '',
            first: this.invitationData.guest_first || '',
            last: this.invitationData.guest_last || '',
            date: this.invitationData.party_date || '',
            time: this.invitationData.party_time || ''
        };
    }

    addListener(callback) {
        this.listeners.add(callback);
    }

    removeListener(callback) {
        this.listeners.delete(callback);
    }

    notifyListeners(event, data) {
        this.listeners.forEach(callback => callback(event, data));
    }
}

// ===== VIEW =====
class InvitationView {
    constructor() {
        this.invitation_section = document.querySelector("section#invitation");
        this.templates = {
            error: document.querySelector("template#error"),
            multiple_choice: document.querySelector("template#multiple-choice"),
            multiple_choice_item: document.querySelector("template#multiple-choice-item"),
            single_choice: document.querySelector("template#single-choice"),
            single_choice_item: document.querySelector("template#single-choice-item"),
            attendance: document.querySelector("template#attendance"),
            attendance_item: document.querySelector("template#attendance-item"),
            text_input: document.querySelector("template#text-input"),
            number_input: document.querySelector("template#number-input"),
            calendar: document.querySelector("template#calendar"),
            secret_santa: document.querySelector("template#secret-santa"),
            appointment_heatmap: document.querySelector("template#appointment-heatmap"),
            public_stats: document.querySelector("template#public-stats"),
            response_item: document.querySelector("template#response-item"),
            status_saving: document.querySelector("template#status-saving"),
            status_saved: document.querySelector("template#status-saved"),
            status_save: document.querySelector("template#status-save"),
            error_save_failed: document.querySelector("template#error-save-failed"),
            error_no_invitation_id: document.querySelector("template#error-no-invitation-id"),
            error_save_generic: document.querySelector("template#error-save-generic")
        };
    }

    personalizeContent(content, guestData) {
        if (typeof content === 'string') {
            let personalized = content;
            if (guestData) {
                personalized = personalized.replace(/\{\{salutation\}\}/g, guestData.salutation || '');
                personalized = personalized.replace(/\{\{first\}\}/g, guestData.first || '');
                personalized = personalized.replace(/\{\{last\}\}/g, guestData.last || '');
                personalized = personalized.replace(/\{\{name\}\}/g, guestData.name || '');
                personalized = personalized.replace(/\{\{date\}\}/g, guestData.date || '');
                personalized = personalized.replace(/\{\{time\}\}/g, guestData.time || '');
            }
            return personalized;
        }
        return content;
    }

    render(invitation_blocks, invitation_block_answers, other_guests_answers, guestData, isOrganizer, secretSantaAssignment, onInputChange) {
        if (invitation_blocks.length < 1) return;
        this.invitation_section.innerHTML = "";
        invitation_blocks.forEach((block, i) => {
            const blockId = block.id || i.toString(); // Use block ID if available, fallback to index
            const answer = invitation_block_answers.hasOwnProperty(blockId) ? invitation_block_answers[blockId] : null;
            const div = document.createElement("div");
            div.classList.add("block");
            div.appendChild(this.createBlock(block.template, block.content, answer, blockId, other_guests_answers, guestData, isOrganizer, secretSantaAssignment, onInputChange));
            this.invitation_section.appendChild(div);
        });
    }

    createBlock(template, content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, secretSantaAssignment, onInputChange) {
        if (['h1', 'h2', 'h3', 'p', 'code'].includes(template)) {
            const el = document.createElement(template);
            el.textContent = this.personalizeContent(content, guestData);
            return el;
        } else {
            switch (template) {
                case 'multiple_choice':
                    return this.createMultipleChoice(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange);
                case 'single_choice':
                    return this.createSingleChoice(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange);
                case 'attendance':
                    return this.createAttendance(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange);
                case 'text_input':
                    return this.createTextInput(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange);
                case 'number_input':
                    return this.createNumberInput(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange);
                case 'calendar':
                    return this.createCalendar();
                case 'secret_santa':
                    return this.createSecretSanta(content, guestData, secretSantaAssignment);
                case 'appointment_heatmap':
                    return this.createAppointmentHeatmap(content, answer_data, blockId, other_guests_answers, guestData, onInputChange);
                default:
                    return this.templates.error.content.cloneNode(true);
            }
        }
    }

    createSecretSanta(content, guestData, assignment) {
        const block = document.createElement('p');
        block.className = 'secret-santa-assignment-text';
        const prefix = document.documentElement.lang === 'de'
            ? 'Deine Wichtel-Zuordnung'
            : 'Your Secret Santa assignment';
        const missing = document.documentElement.lang === 'de'
            ? 'Noch nicht zugeordnet'
            : 'Not assigned yet';
        block.textContent = `${prefix}: ${assignment || missing}`;
        return block;
    }

    createAppointmentHeatmap(content, answerData, blockId, otherGuestsAnswers, guestData, onInputChange) {
        const block = this.templates.appointment_heatmap.content.cloneNode(true);
        let config;
        try {
            config = typeof content === 'string' ? JSON.parse(content || '{}') : content;
        } catch (_) {
            config = {};
        }
        const days = Array.isArray(config.days) ? config.days.filter(day => day.date) : [];
        const start = this.timeToMinutes(config.start || '08:00');
        const end = this.timeToMinutes(config.end || '18:00');
        const answers = answerData && typeof answerData === 'object' && !Array.isArray(answerData)
            ? { ...answerData }
            : {};
        const otherCounts = {};
        (otherGuestsAnswers || []).forEach(guestAnswers => {
            const heatmapAnswer = guestAnswers[blockId]?.answer;
            if (heatmapAnswer && typeof heatmapAnswer === 'object') {
                Object.entries(heatmapAnswer).forEach(([slot, available]) => {
                    if (available) otherCounts[slot] = (otherCounts[slot] || 0) + 1;
                });
            }
        });

        const scroll = block.querySelector('.appointment-heatmap-scroll');
        const label = typeof config.label === 'string' && config.label.trim()
            ? config.label
            : (document.documentElement.lang === 'de' ? 'Termin finden' : 'Find a time');
        block.querySelector('h3').textContent = this.personalizeContent(label, guestData);
        if (!days.length || end <= start) {
            scroll.textContent = 'No appointment times configured yet.';
            return block;
        }

        const table = document.createElement('table');
        table.className = 'appointment-heatmap';
        table.classList.toggle('wide', days.length > 4);
        const header = document.createElement('tr');
        header.appendChild(document.createElement('th'));
        days.forEach(day => {
            const cell = document.createElement('th');
            cell.textContent = day.date;
            header.appendChild(cell);
        });
        const thead = document.createElement('thead');
        thead.appendChild(header);
        table.appendChild(thead);
        const tbody = document.createElement('tbody');
        const cells = [];
        for (let minutes = start; minutes < end; minutes += 15) {
            const row = document.createElement('tr');
            const time = document.createElement('th');
            time.textContent = this.minutesToTime(minutes);
            row.appendChild(time);
            days.forEach(day => {
                const slot = `${day.date}T${this.minutesToTime(minutes)}`;
                const cell = document.createElement('td');
                cell.dataset.date = day.date;
                const button = document.createElement('button');
                button.type = 'button';
                button.className = 'appointment-heatmap-cell';
                button.setAttribute('aria-label', `${day.date} ${this.minutesToTime(minutes)}`);
                const unavailable = (day.unavailable || []).some(interval => this.intervalContains(interval, minutes));
                button.disabled = unavailable;
                button.addEventListener('click', () => {
                    answers[slot] = !answers[slot];
                    onInputChange(blockId, answers);
                    updateCells();
                });
                cell.appendChild(button);
                row.appendChild(cell);
                cells.push({ button, slot, unavailable });
            });
            tbody.appendChild(row);
        }
        table.appendChild(tbody);
        scroll.appendChild(table);

        const updateCells = () => {
            cells.forEach(({ button, slot, unavailable }) => {
                button.classList.toggle('selected', !!answers[slot]);
                button.style.setProperty('--availability', otherCounts[slot] || 0);
                button.title = unavailable ? 'Unavailable' : `${otherCounts[slot] || 0} other response(s)`;
            });
        };
        updateCells();
        return block;
    }

    timeToMinutes(value) {
        const [hours, minutes] = String(value).split(':').map(Number);
        return Number.isFinite(hours) && Number.isFinite(minutes) ? hours * 60 + minutes : 0;
    }

    minutesToTime(minutes) {
        return `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;
    }

    intervalContains(interval, minutes) {
        const parts = String(interval).split('-').map(part => this.timeToMinutes(part.trim()));
        return parts.length === 2 && minutes >= parts[0] && minutes < parts[1];
    }

    createMultipleChoice(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange) {
        const mc = this.templates.multiple_choice.content.cloneNode(true);
        let mcContent;
        try {
            mcContent = typeof content === 'string' ? JSON.parse(content) : content;
        } catch {
            mcContent = { label: content, options: ["Yes", "No"] };
        }

        mc.querySelector("label").textContent = this.personalizeContent(mcContent.label, guestData);
        const ul = mc.querySelector('ul');

        const currentAnswer = answer_data || [];
        const isPublic = mcContent.public === true;

        // Calculate stats if this block is public or user is organizer
        let optionCounts = [];
        let optionGuestNames = []; // Track which guests selected each option
        if ((isPublic || isOrganizer) && other_guests_answers) {
            optionCounts = new Array(mcContent.options.length).fill(0);
            optionGuestNames = new Array(mcContent.options.length).fill().map(() => []);

            // Include other guests' answers
            other_guests_answers.forEach(guestAnswers => {
                const blockAnswerData = guestAnswers[blockId];
                if (blockAnswerData) {
                    const blockAnswer = blockAnswerData.answer;
                    const guestName = blockAnswerData.guest_name;

                    if (Array.isArray(blockAnswer)) {
                        blockAnswer.forEach((selected, optionIndex) => {
                            if (selected && optionIndex < optionCounts.length) {
                                optionCounts[optionIndex]++;
                                optionGuestNames[optionIndex].push(guestName);
                            }
                        });
                    }
                }
            });

            // Include current user's answer
            if (Array.isArray(currentAnswer)) {
                currentAnswer.forEach((selected, optionIndex) => {
                    if (selected && optionIndex < optionCounts.length) {
                        optionCounts[optionIndex]++;
                    }
                });
            }
        }

        mcContent.options.forEach((o, i) => {
            const mci = this.templates.multiple_choice_item.content.cloneNode(true);
            const li = mci.querySelector('li');
            const checkbox = li.querySelector('input');
            const span = li.querySelector('span');

            // Set option text with public stats and guest names if available
            if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                const count = optionCounts[i] || 0;
                const names = optionGuestNames[i] || [];
                if (names.length > 0) {
                    span.textContent = `${o} (${count}) - ${names.join(', ')}`;
                } else {
                    span.textContent = `${o} (${count})`;
                }
            } else {
                span.textContent = o;
            }

            checkbox.checked = !!currentAnswer[i];

            const updateAnswer = () => {
                // Get all checkboxes for this multiple choice question
                const allCheckboxes = ul.querySelectorAll('input[type="checkbox"]');
                const newAnswers = Array.from(allCheckboxes).map(cb => cb.checked);
                onInputChange(blockId, newAnswers);

                // Update stats in real-time
                updateStatsDisplay();
            };

            const updateStatsDisplay = () => {
                if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                    // Recalculate counts including current selections
                    const updatedCounts = new Array(mcContent.options.length).fill(0);
                    const updatedGuestNames = new Array(mcContent.options.length).fill().map(() => []);

                    // Include other guests' answers
                    other_guests_answers.forEach(guestAnswers => {
                        const blockAnswerData = guestAnswers[blockId];
                        if (blockAnswerData) {
                            const blockAnswer = blockAnswerData.answer;
                            const guestName = blockAnswerData.guest_name;

                            if (Array.isArray(blockAnswer)) {
                                blockAnswer.forEach((selected, optionIndex) => {
                                    if (selected && optionIndex < updatedCounts.length) {
                                        updatedCounts[optionIndex]++;
                                        updatedGuestNames[optionIndex].push(guestName);
                                    }
                                });
                            }
                        }
                    });

                    // Include current user's selections
                    const currentSelections = Array.from(ul.querySelectorAll('input[type="checkbox"]')).map(cb => cb.checked);
                    currentSelections.forEach((selected, optionIndex) => {
                        if (selected && optionIndex < updatedCounts.length) {
                            updatedCounts[optionIndex]++;
                        }
                    });

                    // Update all span texts with new counts and guest names
                    mcContent.options.forEach((o, i) => {
                        const currentSpan = ul.querySelectorAll('span')[i];
                        if (currentSpan) {
                            const count = updatedCounts[i] || 0;
                            const names = updatedGuestNames[i] || [];
                            if (names.length > 0) {
                                currentSpan.textContent = `${o} (${count}) - ${names.join(', ')}`;
                            } else {
                                currentSpan.textContent = `${o} (${count})`;
                            }
                        }
                    });
                }
            };

            checkbox.addEventListener('change', updateAnswer);

            li.addEventListener('click', function (e) {
                if (e.target !== checkbox) {
                    checkbox.checked = !checkbox.checked;
                    updateAnswer();
                }
            });

            ul.appendChild(li);
        });
        return mc;
    }

    createSingleChoice(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange) {
        const sc = this.templates.single_choice.content.cloneNode(true);
        let scContent;
        try {
            scContent = typeof content === 'string' ? JSON.parse(content) : content;
        } catch {
            scContent = { label: content, options: ["Yes", "No"] };
        }

        sc.querySelector("label").textContent = this.personalizeContent(scContent.label, guestData);
        const ul = sc.querySelector('ul');

        const currentAnswer = answer_data !== undefined && answer_data !== null ? answer_data : -1; // Single choice uses index, -1 means no selection
        const isPublic = scContent.public === true;
        const radioGroupName = `single_choice_${blockId}`;

        // Calculate stats if this block is public or user is organizer
        let optionCounts = [];
        let optionGuestNames = []; // Track which guests selected each option
        if ((isPublic || isOrganizer) && other_guests_answers) {
            optionCounts = new Array(scContent.options.length).fill(0);
            optionGuestNames = new Array(scContent.options.length).fill().map(() => []);

            // Include other guests' answers
            other_guests_answers.forEach(guestAnswers => {
                const blockAnswerData = guestAnswers[blockId];
                if (blockAnswerData) {
                    const blockAnswer = blockAnswerData.answer;
                    const guestName = blockAnswerData.guest_name;

                    if (typeof blockAnswer === 'number' && blockAnswer >= 0 && blockAnswer < optionCounts.length) {
                        optionCounts[blockAnswer]++;
                        optionGuestNames[blockAnswer].push(guestName);
                    }
                }
            });

            // Include current user's answer
            if (typeof currentAnswer === 'number' && currentAnswer >= 0 && currentAnswer < optionCounts.length) {
                optionCounts[currentAnswer]++;
            }
        }

        scContent.options.forEach((o, i) => {
            const sci = this.templates.single_choice_item.content.cloneNode(true);
            const li = sci.querySelector('li');
            const radio = li.querySelector('input');
            const span = li.querySelector('span');

            // Set unique name for radio group
            radio.name = radioGroupName;
            radio.value = i;

            // Set option text with public stats and guest names if available
            if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                const count = optionCounts[i] || 0;
                const names = optionGuestNames[i] || [];
                if (names.length > 0) {
                    span.textContent = `${o} (${count}) - ${names.join(', ')}`;
                } else {
                    span.textContent = `${o} (${count})`;
                }
            } else {
                span.textContent = o;
            }

            radio.checked = currentAnswer === i;

            const updateAnswer = () => {
                const selectedRadio = ul.querySelector('input[type="radio"]:checked');
                const selectedIndex = selectedRadio ? parseInt(selectedRadio.value) : -1;
                onInputChange(blockId, selectedIndex);

                // Update stats in real-time
                updateStatsDisplay();
            };

            const updateStatsDisplay = () => {
                if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                    // Recalculate counts including current selection
                    const updatedCounts = new Array(scContent.options.length).fill(0);
                    const updatedGuestNames = new Array(scContent.options.length).fill().map(() => []);

                    // Include other guests' answers
                    other_guests_answers.forEach(guestAnswers => {
                        const blockAnswerData = guestAnswers[blockId];
                        if (blockAnswerData) {
                            const blockAnswer = blockAnswerData.answer;
                            const guestName = blockAnswerData.guest_name;

                            if (typeof blockAnswer === 'number' && blockAnswer >= 0 && blockAnswer < updatedCounts.length) {
                                updatedCounts[blockAnswer]++;
                                updatedGuestNames[blockAnswer].push(guestName);
                            }
                        }
                    });

                    // Include current user's selection
                    const selectedRadio = ul.querySelector('input[type="radio"]:checked');
                    if (selectedRadio) {
                        const selectedIndex = parseInt(selectedRadio.value);
                        if (selectedIndex >= 0 && selectedIndex < updatedCounts.length) {
                            updatedCounts[selectedIndex]++;
                        }
                    }

                    // Update all span texts with new counts and guest names
                    scContent.options.forEach((o, i) => {
                        const currentSpan = ul.querySelectorAll('span')[i];
                        if (currentSpan) {
                            const count = updatedCounts[i] || 0;
                            const names = updatedGuestNames[i] || [];
                            if (names.length > 0) {
                                currentSpan.textContent = `${o} (${count}) - ${names.join(', ')}`;
                            } else {
                                currentSpan.textContent = `${o} (${count})`;
                            }
                        }
                    });
                }
            };

            radio.addEventListener('change', updateAnswer);

            li.addEventListener('click', function (e) {
                if (e.target !== radio) {
                    radio.checked = true;
                    updateAnswer();
                }
            });

            ul.appendChild(li);
        });
        return sc;
    }

    createAttendance(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange) {
        const at = this.templates.attendance.content.cloneNode(true);
        let atContent;
        try {
            atContent = typeof content === 'string' ? JSON.parse(content) : content;
        } catch {
            atContent = { label: content, options: ["Yes", "Maybe", "No"] };
        }

        // If no options specified, use default attendance options
        if (!atContent.options || atContent.options.length === 0) {
            atContent.options = ["Yes", "Maybe", "No"];
        }

        at.querySelector("label").textContent = this.personalizeContent(atContent.label, guestData);
        const ul = at.querySelector('ul');

        const currentAnswer = answer_data !== undefined && answer_data !== null ? answer_data : -1;
        const isPublic = atContent.public === true;
        const radioGroupName = `attendance_${blockId}`;

        // Calculate stats if this block is public or user is organizer
        let optionCounts = [];
        let optionGuestNames = [];
        if ((isPublic || isOrganizer) && other_guests_answers) {
            optionCounts = new Array(atContent.options.length).fill(0);
            optionGuestNames = new Array(atContent.options.length).fill().map(() => []);

            // Include other guests' answers
            other_guests_answers.forEach(guestAnswers => {
                const blockAnswerData = guestAnswers[blockId];
                if (blockAnswerData) {
                    const blockAnswer = blockAnswerData.answer;
                    const guestName = blockAnswerData.guest_name;

                    if (typeof blockAnswer === 'number' && blockAnswer >= 0 && blockAnswer < optionCounts.length) {
                        optionCounts[blockAnswer]++;
                        optionGuestNames[blockAnswer].push(guestName);
                    }
                }
            });

            // Include current user's answer
            if (typeof currentAnswer === 'number' && currentAnswer >= 0 && currentAnswer < optionCounts.length) {
                optionCounts[currentAnswer]++;
            }
        }

        atContent.options.forEach((o, i) => {
            const ati = this.templates.attendance_item.content.cloneNode(true);
            const li = ati.querySelector('li');
            const radio = li.querySelector('input');
            const span = li.querySelector('span');

            radio.name = radioGroupName;
            radio.value = i;

            // Set option text with public stats and guest names if available
            if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                const count = optionCounts[i] || 0;
                const names = optionGuestNames[i] || [];
                if (names.length > 0) {
                    span.textContent = `${o} (${count}) - ${names.join(', ')}`;
                } else {
                    span.textContent = `${o} (${count})`;
                }
            } else {
                span.textContent = o;
            }

            radio.checked = currentAnswer === i;

            const updateAnswer = () => {
                const selectedRadio = ul.querySelector('input[type="radio"]:checked');
                const selectedIndex = selectedRadio ? parseInt(selectedRadio.value) : -1;
                onInputChange(blockId, selectedIndex);

                // Update stats in real-time
                updateStatsDisplay();
            };

            const updateStatsDisplay = () => {
                if ((isPublic || isOrganizer) && optionCounts.length > 0) {
                    const updatedCounts = new Array(atContent.options.length).fill(0);
                    const updatedGuestNames = new Array(atContent.options.length).fill().map(() => []);

                    other_guests_answers.forEach(guestAnswers => {
                        const blockAnswerData = guestAnswers[blockId];
                        if (blockAnswerData) {
                            const blockAnswer = blockAnswerData.answer;
                            const guestName = blockAnswerData.guest_name;

                            if (typeof blockAnswer === 'number' && blockAnswer >= 0 && blockAnswer < updatedCounts.length) {
                                updatedCounts[blockAnswer]++;
                                updatedGuestNames[blockAnswer].push(guestName);
                            }
                        }
                    });

                    const selectedRadio = ul.querySelector('input[type="radio"]:checked');
                    if (selectedRadio) {
                        const selectedIndex = parseInt(selectedRadio.value);
                        if (selectedIndex >= 0 && selectedIndex < updatedCounts.length) {
                            updatedCounts[selectedIndex]++;
                        }
                    }

                    atContent.options.forEach((o, i) => {
                        const currentSpan = ul.querySelectorAll('span')[i];
                        if (currentSpan) {
                            const count = updatedCounts[i] || 0;
                            const names = updatedGuestNames[i] || [];
                            if (names.length > 0) {
                                currentSpan.textContent = `${o} (${count}) - ${names.join(', ')}`;
                            } else {
                                currentSpan.textContent = `${o} (${count})`;
                            }
                        }
                    });
                }
            };

            radio.addEventListener('change', updateAnswer);

            li.addEventListener('click', function (e) {
                if (e.target !== radio) {
                    radio.checked = true;
                    updateAnswer();
                }
            });

            ul.appendChild(li);
        });
        return at;
    }

    createTextInput(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange) {
        const ti = this.templates.text_input.content.cloneNode(true);
        const textInput = ti.querySelector("input");

        let textContent;
        try {
            textContent = typeof content === 'string' ? JSON.parse(content) : content;
            // Handle case where content is an array (from YAML parsing)
            if (Array.isArray(textContent) && textContent.length > 0) {
                textContent = textContent[0];
            }
        } catch {
            textContent = { label: content };
        }

        // Handle both string and object content
        const label = typeof textContent === 'object' ? textContent.label : textContent;
        const isPublic = typeof textContent === 'object' && textContent.public === true;

        ti.querySelector("label").textContent = this.personalizeContent(label, guestData);
        textInput.value = answer_data || '';

        textInput.addEventListener('input', () => {
            onInputChange(blockId, textInput.value);
        });

        // Add public stats if enabled or user is organizer
        if ((isPublic || isOrganizer) && other_guests_answers) {
            const otherAnswers = [];
            other_guests_answers.forEach(guestAnswers => {
                const blockAnswerData = guestAnswers[blockId];
                if (blockAnswerData) {
                    const blockAnswer = blockAnswerData.answer;
                    const guestName = blockAnswerData.guest_name;

                    if (blockAnswer && typeof blockAnswer === 'string' && blockAnswer.trim() !== '') {
                        otherAnswers.push({ answer: blockAnswer, guest_name: guestName });
                    }
                }
            });

            if (otherAnswers.length > 0) {
                const statsDiv = this.templates.public_stats.content.cloneNode(true);
                const responsesContainer = statsDiv.querySelector('.other-responses');

                otherAnswers.forEach(({ answer, guest_name }) => {
                    const responseItem = this.templates.response_item.content.cloneNode(true);
                    responseItem.querySelector('.response-item').textContent = `${answer} - ${guest_name}`;
                    responsesContainer.appendChild(responseItem);
                });

                ti.appendChild(statsDiv);
            }
        }

        return ti;
    }

    createNumberInput(content, answer_data, blockId, other_guests_answers, guestData, isOrganizer, onInputChange) {
        const ni = this.templates.number_input.content.cloneNode(true);
        const numberInput = ni.querySelector("input");

        let numberContent;
        try {
            numberContent = typeof content === 'string' ? JSON.parse(content) : content;
            // Handle case where content is an array (from YAML parsing)
            if (Array.isArray(numberContent) && numberContent.length > 0) {
                numberContent = numberContent[0];
            }
        } catch {
            numberContent = { label: content };
        }

        // Handle both string and object content
        const label = typeof numberContent === 'object' ? numberContent.label : numberContent;
        const isPublic = typeof numberContent === 'object' && numberContent.public === true;

        ni.querySelector("label").textContent = this.personalizeContent(label, guestData);
        numberInput.value = answer_data || '';

        numberInput.addEventListener('input', () => {
            onInputChange(blockId, numberInput.value);
        });

        // Add public stats if enabled or user is organizer
        if ((isPublic || isOrganizer) && other_guests_answers) {
            const otherAnswers = [];
            other_guests_answers.forEach(guestAnswers => {
                const blockAnswerData = guestAnswers[blockId];
                if (blockAnswerData) {
                    const blockAnswer = blockAnswerData.answer;
                    const guestName = blockAnswerData.guest_name;

                    if (blockAnswer && typeof blockAnswer === 'string' && blockAnswer.trim() !== '') {
                        otherAnswers.push({ answer: blockAnswer, guest_name: guestName });
                    }
                }
            });

            if (otherAnswers.length > 0) {
                const statsDiv = this.templates.public_stats.content.cloneNode(true);
                const responsesContainer = statsDiv.querySelector('.other-responses');

                otherAnswers.forEach(({ answer, guest_name }) => {
                    const responseItem = this.templates.response_item.content.cloneNode(true);
                    responseItem.querySelector('.response-item').textContent = `${answer} - ${guest_name}`;
                    responsesContainer.appendChild(responseItem);
                });

                ni.appendChild(statsDiv);
            }
        }

        return ni;
    }

    createCalendar() {
        const cal = this.templates.calendar.content.cloneNode(true);
        const downloadBtn = cal.querySelector('.download-calendar-btn');

        downloadBtn.addEventListener('click', async () => {
            // Get the invitation ID from the URL
            const url = new URL(window.location.href);
            const invitationId = url.pathname.split('/').pop();

            if (!invitationId) {
                console.error('No invitation ID found');
                return;
            }

            try {
                // Open the .ics file in a new window/tab, allowing the browser/OS to handle it
                // This typically prompts the user to add it to their calendar app
                window.open(`/api/invitations/${invitationId}/calendar`, '_blank');
            } catch (error) {
                console.error('Error opening calendar:', error);
                alert('Failed to open calendar file. Please try again.');
            }
        });

        return cal;
    }

    showSaveStatus(status, message) {
        const saveButton = document.querySelector("#form-save");
        if (!saveButton) return;

        switch (status) {
            case 'saving':
                saveButton.disabled = true;
                saveButton.textContent = this.templates.status_saving.content.textContent;
                break;
            case 'success':
                saveButton.textContent = this.templates.status_saved.content.textContent;
                saveButton.style.background = "#28a745";
                setTimeout(() => {
                    saveButton.textContent = this.templates.status_save.content.textContent;
                    saveButton.style.background = "";
                    saveButton.disabled = false;
                }, 2000);
                break;
            case 'error':
                // Show error message in the button itself
                saveButton.textContent = message || this.templates.error_save_failed.content.textContent;
                saveButton.style.background = "#dc3545";
                saveButton.style.color = "#ffffff";
                setTimeout(() => {
                    saveButton.textContent = this.templates.status_save.content.textContent;
                    saveButton.style.background = "";
                    saveButton.style.color = "";
                    saveButton.disabled = false;
                }, 4000);
                break;
        }
    }
}

// ===== CONTROLLER =====
class InvitationController {
    constructor() {
        this.model = new InvitationModel();
        this.view = new InvitationView();
        this.init();
    }

    init() {
        // Set up model listeners
        this.model.addListener((event, data) => {
            if (event === 'dataLoaded') {
                this.renderInvitation();
            }
        });

        // Set up save button
        this.setupSaveButton();

        // Load invitation data
        this.loadInvitationData();
    }

    async loadInvitationData() {
        try {
            const data = await this.getDetails();
            this.model.setInvitationData(data);

            // Initialize model with existing answers
            if (data.invitation_block_answers) {
                Object.entries(data.invitation_block_answers).forEach(([blockId, answer]) => {
                    this.model.setAnswer(blockId, answer);
                });
            }
        } catch (error) {
            console.error('Failed to load invitation data:', error);
        }
    }

    renderInvitation() {
        const data = this.model.getInvitationData();
        if (!data) return;

        this.applyTheme(data.theme);
        this.view.render(
            data.invitation_blocks,
            data.invitation_block_answers || {},
            data.other_guests_answers || [],
            this.model.getGuestData(), // Pass guest data object for personalization
            data.is_organizer || false, // Pass organizer status to view
            data.secret_santa_assignment,
            (blockId, value) => this.model.setAnswer(blockId, value)
        );
    }

    applyTheme(theme) {
        const colors = {
            colorwash: [theme?.color_a, theme?.color_b],
            christmas: ['#165B33', '#BB2528'],
            easter: ['#e9d8a6', '#b9e4c9'],
            birthday: ['#ff6b6b', '#f7c948']
        };
        const kind = Object.prototype.hasOwnProperty.call(colors, theme?.kind) ? theme.kind : 'colorwash';
        const [colorA, colorB] = kind === 'colorwash'
            ? colors.colorwash
            : colors[kind];
        const validHex = color => typeof color === 'string' && /^#[\da-f]{6}$/i.test(color);
        const firstColor = validHex(colorA) ? colorA : '#667eea';
        const secondColor = validHex(colorB) ? colorB : '#764ba2';
        const gradient = `linear-gradient(135deg, ${firstColor} 0%, ${secondColor} 100%)`;
        const [red, green, blue] = firstColor.slice(1).match(/.{2}/g).map(channel => parseInt(channel, 16));
        document.documentElement.style.setProperty('--theme-primary', firstColor);
        document.documentElement.style.setProperty('--theme-primary-rgb', `${red}, ${green}, ${blue}`);
        document.documentElement.style.setProperty('--theme-secondary', secondColor);

        if (kind === 'colorwash') {
            document.documentElement.style.backgroundImage = gradient;
            return;
        }

        const emojis = {
            christmas: '🎄🎁🔔',
            easter: '🐣🥚🌷',
            birthday: '🎂🎈🎉'
        };
        const pattern = `<svg xmlns="http://www.w3.org/2000/svg" width="960" height="456" viewBox="-160 -76 1280 608"><defs><pattern id="emoji" width="112" height="30" patternUnits="userSpaceOnUse" patternTransform="rotate(135)"><text x="0" y="25" font-size="24" textLength="112" lengthAdjust="spacingAndGlyphs" transform="rotate(180 56 15)">${emojis[kind]}</text></pattern></defs><rect x="-160" y="-76" width="1280" height="608" fill="url(#emoji)" opacity=".25"/></svg>`;
        document.documentElement.style.backgroundImage =
            `url("data:image/svg+xml,${encodeURIComponent(pattern)}"), ${gradient}`;
        document.documentElement.style.backgroundSize = 'cover, 100% 100%';
        document.documentElement.style.backgroundPosition = 'center, center';
        document.documentElement.style.backgroundRepeat = 'no-repeat';
    }

    setupSaveButton() {
        const saveButton = document.querySelector("#form-save");
        if (saveButton) {
            saveButton.addEventListener('click', () => this.saveAnswers());
        }
    }

    async getDetails() {
        const path = window.location.pathname.split('/').filter(Boolean);
        const invitationId = path.length > 0 ? path[0] : null;
        if (invitationId) {
            try {
                const response = await fetch(`/api/invitations/${invitationId}`);
                if (!response.ok) throw new Error('Network response was not ok');
                const data = await response.json();

                // Save invitation to localStorage
                saveInvitationToLocalStorage(invitationId, data);

                return data;
            } catch (_error) { }
        }
        return { invitation_blocks: [], invitation_block_answers: {}, other_guests_answers: [] };
    }

    async saveAnswers() {
        const path = window.location.pathname.split('/').filter(Boolean);
        const invitationId = path.length > 0 ? path[0] : null;

        if (!invitationId) {
            this.view.showSaveStatus('error', this.view.templates.error_no_invitation_id.content.textContent);
            return;
        }

        // Check if this is a public party view
        const invitationData = this.model.getInvitationData();
        if (invitationData && invitationData.is_public_view) {
            // Store answers in localStorage and redirect to registration page
            localStorage.setItem('public_party_answers', JSON.stringify({
                partyId: invitationData.party_id,
                answers: this.model.getAllAnswers()
            }));

            // Redirect to registration page
            window.location.href = '/register';
            return;
        }

        try {
            this.view.showSaveStatus('saving');

            const response = await fetch(`/api/invitations/${invitationId}`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                },
                body: JSON.stringify({ answers: this.model.getAllAnswers() })
            });

            const result = await response.json();

            if (response.ok) {
                if (result.status === 'registration_required') {
                    // Shouldn't happen, but handle it anyway
                    localStorage.setItem('public_party_answers', JSON.stringify({
                        partyId: invitationId,
                        answers: this.model.getAllAnswers()
                    }));
                    window.location.href = '/register';
                } else {
                    this.view.showSaveStatus('success');
                    
                    // Associate guest with device subscription
                    const invitationData = this.model.getInvitationData();
                    const guestId = invitationData?.guest_id;
                    
                    if (guestId) {
                        // Import and call associateGuestWithDevice function
                        import('/static/web-push.js').then(async (webPush) => {
                            try {
                                await webPush.associateGuestWithDevice(guestId);
                            } catch (error) {
                                console.log('Push notification association skipped or failed:', error);
                            }
                        });
                    }
                }
            } else {
                throw new Error(result.error || 'Save failed');
            }
        } catch (error) {
            console.error('Error saving answers:', error);
            this.view.showSaveStatus('error', error.message);
        }
    }
}

// Global instances (for backward compatibility)
const model = new InvitationModel();
const userAnswers = model.answers; // Backward compatibility

// Initialize the application
document.addEventListener('DOMContentLoaded', () => {
    new InvitationController();
});
