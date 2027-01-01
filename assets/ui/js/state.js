// Simple Iscsi - High Performance Diskless Boot & Storage Manager
// Genesis Design System Core Controller

// Global App State
let activeTab = 'dashboard';
let stats = {};
let configObj = null; // Parsed config.toml representation
let clientsObj = { client: [] }; // Parsed clients.toml representation
let activeSessionsMap = new Map();
let clientSpeedHistory = new Map();
let availableNetworkIps = [];
let renderedDashboardIps = [];
let renderedClientMacs = [];
let selectedContextClient = null;
let confirmCallback = null;
let selectedClientMacs = new Set();
let clientColumns = null;
let clientDrag = { active: false, mode: true, moved: false, suppressClickUntil: 0 };
let tftpFoldersCache = [];

