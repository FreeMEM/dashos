// Generado por tools/wayland_tablas.py desde wayland/protocolos/*.xml (licencia MIT, ver esos ficheros).
// No se edita a mano.

use crate::{Arg, Interface, Kind, Message};

pub static WL_DISPLAY: Interface = Interface {
    name: "wl_display",
    version: 1,
    requests: &[
        Message { name: "sync", since: 1, destructor: false, args: &[Arg { name: "callback", kind: Kind::NewId, nullable: false, interface: Some("wl_callback") }] },
        Message { name: "get_registry", since: 1, destructor: false, args: &[Arg { name: "registry", kind: Kind::NewId, nullable: false, interface: Some("wl_registry") }] },
    ],
    events: &[
        Message { name: "error", since: 1, destructor: false, args: &[Arg { name: "object_id", kind: Kind::Object, nullable: false, interface: None }, Arg { name: "code", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "message", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "delete_id", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_display`.
pub mod wl_display {
    pub mod req {
        pub const SYNC: u16 = 0;
        pub const GET_REGISTRY: u16 = 1;
    }
    pub mod ev {
        pub const ERROR: u16 = 0;
        pub const DELETE_ID: u16 = 1;
    }
}

pub static WL_REGISTRY: Interface = Interface {
    name: "wl_registry",
    version: 1,
    requests: &[
        Message { name: "bind", since: 1, destructor: false, args: &[Arg { name: "name", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "id", kind: Kind::NewId, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "global", since: 1, destructor: false, args: &[Arg { name: "name", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "interface", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "version", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "global_remove", since: 1, destructor: false, args: &[Arg { name: "name", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_registry`.
pub mod wl_registry {
    pub mod req {
        pub const BIND: u16 = 0;
    }
    pub mod ev {
        pub const GLOBAL: u16 = 0;
        pub const GLOBAL_REMOVE: u16 = 1;
    }
}

pub static WL_CALLBACK: Interface = Interface {
    name: "wl_callback",
    version: 1,
    requests: &[

    ],
    events: &[
        Message { name: "done", since: 1, destructor: true, args: &[Arg { name: "callback_data", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_callback`.
pub mod wl_callback {
    pub mod req {
    }
    pub mod ev {
        pub const DONE: u16 = 0;
    }
}

pub static WL_COMPOSITOR: Interface = Interface {
    name: "wl_compositor",
    version: 7,
    requests: &[
        Message { name: "create_surface", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "create_region", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_region") }] },
        Message { name: "release", since: 7, destructor: true, args: &[] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_compositor`.
pub mod wl_compositor {
    pub mod req {
        pub const CREATE_SURFACE: u16 = 0;
        pub const CREATE_REGION: u16 = 1;
        pub const RELEASE: u16 = 2;
    }
    pub mod ev {
    }
}

pub static WL_SHM_POOL: Interface = Interface {
    name: "wl_shm_pool",
    version: 3,
    requests: &[
        Message { name: "create_buffer", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_buffer") }, Arg { name: "offset", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "stride", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "resize", since: 1, destructor: false, args: &[Arg { name: "size", kind: Kind::Int, nullable: false, interface: None }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_shm_pool`.
pub mod wl_shm_pool {
    pub mod req {
        pub const CREATE_BUFFER: u16 = 0;
        pub const DESTROY: u16 = 1;
        pub const RESIZE: u16 = 2;
    }
    pub mod ev {
    }
}

pub static WL_SHM: Interface = Interface {
    name: "wl_shm",
    version: 3,
    requests: &[
        Message { name: "create_pool", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_shm_pool") }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }, Arg { name: "size", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "release", since: 2, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "format", since: 1, destructor: false, args: &[Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_shm`.
pub mod wl_shm {
    pub mod req {
        pub const CREATE_POOL: u16 = 0;
        pub const RELEASE: u16 = 1;
    }
    pub mod ev {
        pub const FORMAT: u16 = 0;
    }
}

pub static WL_BUFFER: Interface = Interface {
    name: "wl_buffer",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "release", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `wl_buffer`.
pub mod wl_buffer {
    pub mod req {
        pub const DESTROY: u16 = 0;
    }
    pub mod ev {
        pub const RELEASE: u16 = 0;
    }
}

pub static WL_DATA_OFFER: Interface = Interface {
    name: "wl_data_offer",
    version: 4,
    requests: &[
        Message { name: "accept", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "mime_type", kind: Kind::Str, nullable: true, interface: None }] },
        Message { name: "receive", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "finish", since: 3, destructor: false, args: &[] },
        Message { name: "set_actions", since: 3, destructor: false, args: &[Arg { name: "dnd_actions", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "preferred_action", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "offer", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "source_actions", since: 3, destructor: false, args: &[Arg { name: "source_actions", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "action", since: 3, destructor: false, args: &[Arg { name: "dnd_action", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_data_offer`.
pub mod wl_data_offer {
    pub mod req {
        pub const ACCEPT: u16 = 0;
        pub const RECEIVE: u16 = 1;
        pub const DESTROY: u16 = 2;
        pub const FINISH: u16 = 3;
        pub const SET_ACTIONS: u16 = 4;
    }
    pub mod ev {
        pub const OFFER: u16 = 0;
        pub const SOURCE_ACTIONS: u16 = 1;
        pub const ACTION: u16 = 2;
    }
}

pub static WL_DATA_SOURCE: Interface = Interface {
    name: "wl_data_source",
    version: 4,
    requests: &[
        Message { name: "offer", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_actions", since: 3, destructor: false, args: &[Arg { name: "dnd_actions", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "target", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: true, interface: None }] },
        Message { name: "send", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }] },
        Message { name: "cancelled", since: 1, destructor: false, args: &[] },
        Message { name: "dnd_drop_performed", since: 3, destructor: false, args: &[] },
        Message { name: "dnd_finished", since: 3, destructor: false, args: &[] },
        Message { name: "action", since: 3, destructor: false, args: &[Arg { name: "dnd_action", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_data_source`.
pub mod wl_data_source {
    pub mod req {
        pub const OFFER: u16 = 0;
        pub const DESTROY: u16 = 1;
        pub const SET_ACTIONS: u16 = 2;
    }
    pub mod ev {
        pub const TARGET: u16 = 0;
        pub const SEND: u16 = 1;
        pub const CANCELLED: u16 = 2;
        pub const DND_DROP_PERFORMED: u16 = 3;
        pub const DND_FINISHED: u16 = 4;
        pub const ACTION: u16 = 5;
    }
}

pub static WL_DATA_DEVICE: Interface = Interface {
    name: "wl_data_device",
    version: 4,
    requests: &[
        Message { name: "start_drag", since: 1, destructor: false, args: &[Arg { name: "source", kind: Kind::Object, nullable: true, interface: Some("wl_data_source") }, Arg { name: "origin", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "icon", kind: Kind::Object, nullable: true, interface: Some("wl_surface") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_selection", since: 1, destructor: false, args: &[Arg { name: "source", kind: Kind::Object, nullable: true, interface: Some("wl_data_source") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "release", since: 2, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "data_offer", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_data_offer") }] },
        Message { name: "enter", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "id", kind: Kind::Object, nullable: true, interface: Some("wl_data_offer") }] },
        Message { name: "leave", since: 1, destructor: false, args: &[] },
        Message { name: "motion", since: 1, destructor: false, args: &[Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "drop", since: 1, destructor: false, args: &[] },
        Message { name: "selection", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Object, nullable: true, interface: Some("wl_data_offer") }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_data_device`.
pub mod wl_data_device {
    pub mod req {
        pub const START_DRAG: u16 = 0;
        pub const SET_SELECTION: u16 = 1;
        pub const RELEASE: u16 = 2;
    }
    pub mod ev {
        pub const DATA_OFFER: u16 = 0;
        pub const ENTER: u16 = 1;
        pub const LEAVE: u16 = 2;
        pub const MOTION: u16 = 3;
        pub const DROP: u16 = 4;
        pub const SELECTION: u16 = 5;
    }
}

pub static WL_DATA_DEVICE_MANAGER: Interface = Interface {
    name: "wl_data_device_manager",
    version: 4,
    requests: &[
        Message { name: "create_data_source", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_data_source") }] },
        Message { name: "get_data_device", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_data_device") }, Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }] },
        Message { name: "release", since: 4, destructor: true, args: &[] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_data_device_manager`.
pub mod wl_data_device_manager {
    pub mod req {
        pub const CREATE_DATA_SOURCE: u16 = 0;
        pub const GET_DATA_DEVICE: u16 = 1;
        pub const RELEASE: u16 = 2;
    }
    pub mod ev {
    }
}

pub static WL_SURFACE: Interface = Interface {
    name: "wl_surface",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "attach", since: 1, destructor: false, args: &[Arg { name: "buffer", kind: Kind::Object, nullable: true, interface: Some("wl_buffer") }, Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "damage", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "frame", since: 1, destructor: false, args: &[Arg { name: "callback", kind: Kind::NewId, nullable: false, interface: Some("wl_callback") }] },
        Message { name: "set_opaque_region", since: 1, destructor: false, args: &[Arg { name: "region", kind: Kind::Object, nullable: true, interface: Some("wl_region") }] },
        Message { name: "set_input_region", since: 1, destructor: false, args: &[Arg { name: "region", kind: Kind::Object, nullable: true, interface: Some("wl_region") }] },
        Message { name: "commit", since: 1, destructor: false, args: &[] },
        Message { name: "set_buffer_transform", since: 2, destructor: false, args: &[Arg { name: "transform", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_buffer_scale", since: 3, destructor: false, args: &[Arg { name: "scale", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "damage_buffer", since: 4, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "offset", since: 5, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "get_release", since: 7, destructor: false, args: &[Arg { name: "callback", kind: Kind::NewId, nullable: false, interface: Some("wl_callback") }] },
    ],
    events: &[
        Message { name: "enter", since: 1, destructor: false, args: &[Arg { name: "output", kind: Kind::Object, nullable: false, interface: Some("wl_output") }] },
        Message { name: "leave", since: 1, destructor: false, args: &[Arg { name: "output", kind: Kind::Object, nullable: false, interface: Some("wl_output") }] },
        Message { name: "preferred_buffer_scale", since: 6, destructor: false, args: &[Arg { name: "factor", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "preferred_buffer_transform", since: 6, destructor: false, args: &[Arg { name: "transform", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_surface`.
pub mod wl_surface {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ATTACH: u16 = 1;
        pub const DAMAGE: u16 = 2;
        pub const FRAME: u16 = 3;
        pub const SET_OPAQUE_REGION: u16 = 4;
        pub const SET_INPUT_REGION: u16 = 5;
        pub const COMMIT: u16 = 6;
        pub const SET_BUFFER_TRANSFORM: u16 = 7;
        pub const SET_BUFFER_SCALE: u16 = 8;
        pub const DAMAGE_BUFFER: u16 = 9;
        pub const OFFSET: u16 = 10;
        pub const GET_RELEASE: u16 = 11;
    }
    pub mod ev {
        pub const ENTER: u16 = 0;
        pub const LEAVE: u16 = 1;
        pub const PREFERRED_BUFFER_SCALE: u16 = 2;
        pub const PREFERRED_BUFFER_TRANSFORM: u16 = 3;
    }
}

pub static WL_SEAT: Interface = Interface {
    name: "wl_seat",
    version: 11,
    requests: &[
        Message { name: "get_pointer", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_pointer") }] },
        Message { name: "get_keyboard", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_keyboard") }] },
        Message { name: "get_touch", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_touch") }] },
        Message { name: "release", since: 5, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "capabilities", since: 1, destructor: false, args: &[Arg { name: "capabilities", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "name", since: 2, destructor: false, args: &[Arg { name: "name", kind: Kind::Str, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_seat`.
pub mod wl_seat {
    pub mod req {
        pub const GET_POINTER: u16 = 0;
        pub const GET_KEYBOARD: u16 = 1;
        pub const GET_TOUCH: u16 = 2;
        pub const RELEASE: u16 = 3;
    }
    pub mod ev {
        pub const CAPABILITIES: u16 = 0;
        pub const NAME: u16 = 1;
    }
}

pub static WL_POINTER: Interface = Interface {
    name: "wl_pointer",
    version: 11,
    requests: &[
        Message { name: "set_cursor", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: true, interface: Some("wl_surface") }, Arg { name: "hotspot_x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "hotspot_y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "release", since: 3, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "enter", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "surface_x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "surface_y", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "leave", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "motion", since: 1, destructor: false, args: &[Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface_x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "surface_y", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "button", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "button", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "state", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "axis", since: 1, destructor: false, args: &[Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "axis", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "value", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "frame", since: 5, destructor: false, args: &[] },
        Message { name: "axis_source", since: 5, destructor: false, args: &[Arg { name: "axis_source", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "axis_stop", since: 5, destructor: false, args: &[Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "axis", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "axis_discrete", since: 5, destructor: false, args: &[Arg { name: "axis", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "discrete", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "axis_value120", since: 8, destructor: false, args: &[Arg { name: "axis", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "value120", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "axis_relative_direction", since: 9, destructor: false, args: &[Arg { name: "axis", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "direction", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "warp", since: 11, destructor: false, args: &[Arg { name: "surface_x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "surface_y", kind: Kind::Fixed, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_pointer`.
pub mod wl_pointer {
    pub mod req {
        pub const SET_CURSOR: u16 = 0;
        pub const RELEASE: u16 = 1;
    }
    pub mod ev {
        pub const ENTER: u16 = 0;
        pub const LEAVE: u16 = 1;
        pub const MOTION: u16 = 2;
        pub const BUTTON: u16 = 3;
        pub const AXIS: u16 = 4;
        pub const FRAME: u16 = 5;
        pub const AXIS_SOURCE: u16 = 6;
        pub const AXIS_STOP: u16 = 7;
        pub const AXIS_DISCRETE: u16 = 8;
        pub const AXIS_VALUE120: u16 = 9;
        pub const AXIS_RELATIVE_DIRECTION: u16 = 10;
        pub const WARP: u16 = 11;
    }
}

pub static WL_KEYBOARD: Interface = Interface {
    name: "wl_keyboard",
    version: 11,
    requests: &[
        Message { name: "release", since: 3, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "keymap", since: 1, destructor: false, args: &[Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }, Arg { name: "size", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "enter", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "keys", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "leave", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "key", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "key", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "state", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "modifiers", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "mods_depressed", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "mods_latched", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "mods_locked", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "group", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "repeat_info", since: 4, destructor: false, args: &[Arg { name: "rate", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "delay", kind: Kind::Int, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_keyboard`.
pub mod wl_keyboard {
    pub mod req {
        pub const RELEASE: u16 = 0;
    }
    pub mod ev {
        pub const KEYMAP: u16 = 0;
        pub const ENTER: u16 = 1;
        pub const LEAVE: u16 = 2;
        pub const KEY: u16 = 3;
        pub const MODIFIERS: u16 = 4;
        pub const REPEAT_INFO: u16 = 5;
    }
}

pub static WL_TOUCH: Interface = Interface {
    name: "wl_touch",
    version: 11,
    requests: &[
        Message { name: "release", since: 3, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "down", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "id", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "up", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "id", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "motion", since: 1, destructor: false, args: &[Arg { name: "time", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "id", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "x", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "frame", since: 1, destructor: false, args: &[] },
        Message { name: "cancel", since: 1, destructor: false, args: &[] },
        Message { name: "shape", since: 6, destructor: false, args: &[Arg { name: "id", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "major", kind: Kind::Fixed, nullable: false, interface: None }, Arg { name: "minor", kind: Kind::Fixed, nullable: false, interface: None }] },
        Message { name: "orientation", since: 6, destructor: false, args: &[Arg { name: "id", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "orientation", kind: Kind::Fixed, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_touch`.
pub mod wl_touch {
    pub mod req {
        pub const RELEASE: u16 = 0;
    }
    pub mod ev {
        pub const DOWN: u16 = 0;
        pub const UP: u16 = 1;
        pub const MOTION: u16 = 2;
        pub const FRAME: u16 = 3;
        pub const CANCEL: u16 = 4;
        pub const SHAPE: u16 = 5;
        pub const ORIENTATION: u16 = 6;
    }
}

pub static WL_OUTPUT: Interface = Interface {
    name: "wl_output",
    version: 4,
    requests: &[
        Message { name: "release", since: 3, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "geometry", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "physical_width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "physical_height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "subpixel", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "make", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "model", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "transform", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "mode", since: 1, destructor: false, args: &[Arg { name: "flags", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "refresh", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "done", since: 2, destructor: false, args: &[] },
        Message { name: "scale", since: 2, destructor: false, args: &[Arg { name: "factor", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "name", since: 4, destructor: false, args: &[Arg { name: "name", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "description", since: 4, destructor: false, args: &[Arg { name: "description", kind: Kind::Str, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `wl_output`.
pub mod wl_output {
    pub mod req {
        pub const RELEASE: u16 = 0;
    }
    pub mod ev {
        pub const GEOMETRY: u16 = 0;
        pub const MODE: u16 = 1;
        pub const DONE: u16 = 2;
        pub const SCALE: u16 = 3;
        pub const NAME: u16 = 4;
        pub const DESCRIPTION: u16 = 5;
    }
}

pub static WL_REGION: Interface = Interface {
    name: "wl_region",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "add", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "subtract", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_region`.
pub mod wl_region {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ADD: u16 = 1;
        pub const SUBTRACT: u16 = 2;
    }
    pub mod ev {
    }
}

pub static WL_SUBCOMPOSITOR: Interface = Interface {
    name: "wl_subcompositor",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_subsurface", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("wl_subsurface") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "parent", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_subcompositor`.
pub mod wl_subcompositor {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_SUBSURFACE: u16 = 1;
    }
    pub mod ev {
    }
}

pub static WL_SUBSURFACE: Interface = Interface {
    name: "wl_subsurface",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_position", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "place_above", since: 1, destructor: false, args: &[Arg { name: "sibling", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "place_below", since: 1, destructor: false, args: &[Arg { name: "sibling", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "set_sync", since: 1, destructor: false, args: &[] },
        Message { name: "set_desync", since: 1, destructor: false, args: &[] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_subsurface`.
pub mod wl_subsurface {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const SET_POSITION: u16 = 1;
        pub const PLACE_ABOVE: u16 = 2;
        pub const PLACE_BELOW: u16 = 3;
        pub const SET_SYNC: u16 = 4;
        pub const SET_DESYNC: u16 = 5;
    }
    pub mod ev {
    }
}

pub static WL_FIXES: Interface = Interface {
    name: "wl_fixes",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "destroy_registry", since: 1, destructor: false, args: &[Arg { name: "registry", kind: Kind::Object, nullable: false, interface: Some("wl_registry") }] },
        Message { name: "ack_global_remove", since: 2, destructor: false, args: &[Arg { name: "registry", kind: Kind::Object, nullable: false, interface: Some("wl_registry") }, Arg { name: "name", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wl_fixes`.
pub mod wl_fixes {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const DESTROY_REGISTRY: u16 = 1;
        pub const ACK_GLOBAL_REMOVE: u16 = 2;
    }
    pub mod ev {
    }
}

pub static XDG_WM_BASE: Interface = Interface {
    name: "xdg_wm_base",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "create_positioner", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("xdg_positioner") }] },
        Message { name: "get_xdg_surface", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("xdg_surface") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "pong", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "ping", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `xdg_wm_base`.
pub mod xdg_wm_base {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const CREATE_POSITIONER: u16 = 1;
        pub const GET_XDG_SURFACE: u16 = 2;
        pub const PONG: u16 = 3;
    }
    pub mod ev {
        pub const PING: u16 = 0;
    }
}

pub static XDG_POSITIONER: Interface = Interface {
    name: "xdg_positioner",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_size", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_anchor_rect", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_anchor", since: 1, destructor: false, args: &[Arg { name: "anchor", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_gravity", since: 1, destructor: false, args: &[Arg { name: "gravity", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_constraint_adjustment", since: 1, destructor: false, args: &[Arg { name: "constraint_adjustment", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_offset", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_reactive", since: 3, destructor: false, args: &[] },
        Message { name: "set_parent_size", since: 3, destructor: false, args: &[Arg { name: "parent_width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "parent_height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_parent_configure", since: 3, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `xdg_positioner`.
pub mod xdg_positioner {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const SET_SIZE: u16 = 1;
        pub const SET_ANCHOR_RECT: u16 = 2;
        pub const SET_ANCHOR: u16 = 3;
        pub const SET_GRAVITY: u16 = 4;
        pub const SET_CONSTRAINT_ADJUSTMENT: u16 = 5;
        pub const SET_OFFSET: u16 = 6;
        pub const SET_REACTIVE: u16 = 7;
        pub const SET_PARENT_SIZE: u16 = 8;
        pub const SET_PARENT_CONFIGURE: u16 = 9;
    }
    pub mod ev {
    }
}

pub static XDG_SURFACE: Interface = Interface {
    name: "xdg_surface",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_toplevel", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("xdg_toplevel") }] },
        Message { name: "get_popup", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("xdg_popup") }, Arg { name: "parent", kind: Kind::Object, nullable: true, interface: Some("xdg_surface") }, Arg { name: "positioner", kind: Kind::Object, nullable: false, interface: Some("xdg_positioner") }] },
        Message { name: "set_window_geometry", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "ack_configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `xdg_surface`.
pub mod xdg_surface {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_TOPLEVEL: u16 = 1;
        pub const GET_POPUP: u16 = 2;
        pub const SET_WINDOW_GEOMETRY: u16 = 3;
        pub const ACK_CONFIGURE: u16 = 4;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
    }
}

pub static XDG_TOPLEVEL: Interface = Interface {
    name: "xdg_toplevel",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_parent", since: 1, destructor: false, args: &[Arg { name: "parent", kind: Kind::Object, nullable: true, interface: Some("xdg_toplevel") }] },
        Message { name: "set_title", since: 1, destructor: false, args: &[Arg { name: "title", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "set_app_id", since: 1, destructor: false, args: &[Arg { name: "app_id", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "show_window_menu", since: 1, destructor: false, args: &[Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "move", since: 1, destructor: false, args: &[Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "resize", since: 1, destructor: false, args: &[Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "edges", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_max_size", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_min_size", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_maximized", since: 1, destructor: false, args: &[] },
        Message { name: "unset_maximized", since: 1, destructor: false, args: &[] },
        Message { name: "set_fullscreen", since: 1, destructor: false, args: &[Arg { name: "output", kind: Kind::Object, nullable: true, interface: Some("wl_output") }] },
        Message { name: "unset_fullscreen", since: 1, destructor: false, args: &[] },
        Message { name: "set_minimized", since: 1, destructor: false, args: &[] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "states", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "close", since: 1, destructor: false, args: &[] },
        Message { name: "configure_bounds", since: 4, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "wm_capabilities", since: 5, destructor: false, args: &[Arg { name: "capabilities", kind: Kind::Array, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `xdg_toplevel`.
pub mod xdg_toplevel {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const SET_PARENT: u16 = 1;
        pub const SET_TITLE: u16 = 2;
        pub const SET_APP_ID: u16 = 3;
        pub const SHOW_WINDOW_MENU: u16 = 4;
        pub const MOVE: u16 = 5;
        pub const RESIZE: u16 = 6;
        pub const SET_MAX_SIZE: u16 = 7;
        pub const SET_MIN_SIZE: u16 = 8;
        pub const SET_MAXIMIZED: u16 = 9;
        pub const UNSET_MAXIMIZED: u16 = 10;
        pub const SET_FULLSCREEN: u16 = 11;
        pub const UNSET_FULLSCREEN: u16 = 12;
        pub const SET_MINIMIZED: u16 = 13;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
        pub const CLOSE: u16 = 1;
        pub const CONFIGURE_BOUNDS: u16 = 2;
        pub const WM_CAPABILITIES: u16 = 3;
    }
}

pub static XDG_POPUP: Interface = Interface {
    name: "xdg_popup",
    version: 7,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "grab", since: 1, destructor: false, args: &[Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "reposition", since: 3, destructor: false, args: &[Arg { name: "positioner", kind: Kind::Object, nullable: false, interface: Some("xdg_positioner") }, Arg { name: "token", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "popup_done", since: 1, destructor: false, args: &[] },
        Message { name: "repositioned", since: 3, destructor: false, args: &[Arg { name: "token", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `xdg_popup`.
pub mod xdg_popup {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GRAB: u16 = 1;
        pub const REPOSITION: u16 = 2;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
        pub const POPUP_DONE: u16 = 1;
        pub const REPOSITIONED: u16 = 2;
    }
}

pub static ZWLR_LAYER_SHELL_V1: Interface = Interface {
    name: "zwlr_layer_shell_v1",
    version: 5,
    requests: &[
        Message { name: "get_layer_surface", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zwlr_layer_surface_v1") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "output", kind: Kind::Object, nullable: true, interface: Some("wl_output") }, Arg { name: "layer", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "namespace", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "destroy", since: 3, destructor: true, args: &[] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `zwlr_layer_shell_v1`.
pub mod zwlr_layer_shell_v1 {
    pub mod req {
        pub const GET_LAYER_SURFACE: u16 = 0;
        pub const DESTROY: u16 = 1;
    }
    pub mod ev {
    }
}

pub static ZWLR_LAYER_SURFACE_V1: Interface = Interface {
    name: "zwlr_layer_surface_v1",
    version: 5,
    requests: &[
        Message { name: "set_size", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_anchor", since: 1, destructor: false, args: &[Arg { name: "anchor", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_exclusive_zone", since: 1, destructor: false, args: &[Arg { name: "zone", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_margin", since: 1, destructor: false, args: &[Arg { name: "top", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "right", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "bottom", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "left", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "set_keyboard_interactivity", since: 1, destructor: false, args: &[Arg { name: "keyboard_interactivity", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "get_popup", since: 1, destructor: false, args: &[Arg { name: "popup", kind: Kind::Object, nullable: false, interface: Some("xdg_popup") }] },
        Message { name: "ack_configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_layer", since: 2, destructor: false, args: &[Arg { name: "layer", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_exclusive_edge", since: 5, destructor: false, args: &[Arg { name: "edge", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "closed", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `zwlr_layer_surface_v1`.
pub mod zwlr_layer_surface_v1 {
    pub mod req {
        pub const SET_SIZE: u16 = 0;
        pub const SET_ANCHOR: u16 = 1;
        pub const SET_EXCLUSIVE_ZONE: u16 = 2;
        pub const SET_MARGIN: u16 = 3;
        pub const SET_KEYBOARD_INTERACTIVITY: u16 = 4;
        pub const GET_POPUP: u16 = 5;
        pub const ACK_CONFIGURE: u16 = 6;
        pub const DESTROY: u16 = 7;
        pub const SET_LAYER: u16 = 8;
        pub const SET_EXCLUSIVE_EDGE: u16 = 9;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
        pub const CLOSED: u16 = 1;
    }
}

pub static EXT_SESSION_LOCK_MANAGER_V1: Interface = Interface {
    name: "ext_session_lock_manager_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "lock", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("ext_session_lock_v1") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `ext_session_lock_manager_v1`.
pub mod ext_session_lock_manager_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const LOCK: u16 = 1;
    }
    pub mod ev {
    }
}

pub static EXT_SESSION_LOCK_V1: Interface = Interface {
    name: "ext_session_lock_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_lock_surface", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("ext_session_lock_surface_v1") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "output", kind: Kind::Object, nullable: false, interface: Some("wl_output") }] },
        Message { name: "unlock_and_destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "locked", since: 1, destructor: false, args: &[] },
        Message { name: "finished", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `ext_session_lock_v1`.
pub mod ext_session_lock_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_LOCK_SURFACE: u16 = 1;
        pub const UNLOCK_AND_DESTROY: u16 = 2;
    }
    pub mod ev {
        pub const LOCKED: u16 = 0;
        pub const FINISHED: u16 = 1;
    }
}

pub static EXT_SESSION_LOCK_SURFACE_V1: Interface = Interface {
    name: "ext_session_lock_surface_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "ack_configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "width", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `ext_session_lock_surface_v1`.
pub mod ext_session_lock_surface_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ACK_CONFIGURE: u16 = 1;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
    }
}

pub static ZWP_LINUX_DMABUF_V1: Interface = Interface {
    name: "zwp_linux_dmabuf_v1",
    version: 6,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "create_params", since: 1, destructor: false, args: &[Arg { name: "params_id", kind: Kind::NewId, nullable: false, interface: Some("zwp_linux_buffer_params_v1") }] },
        Message { name: "get_default_feedback", since: 4, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zwp_linux_dmabuf_feedback_v1") }] },
        Message { name: "get_surface_feedback", since: 4, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zwp_linux_dmabuf_feedback_v1") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
    ],
    events: &[
        Message { name: "format", since: 1, destructor: false, args: &[Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "modifier", since: 3, destructor: false, args: &[Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "modifier_hi", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "modifier_lo", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_linux_dmabuf_v1`.
pub mod zwp_linux_dmabuf_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const CREATE_PARAMS: u16 = 1;
        pub const GET_DEFAULT_FEEDBACK: u16 = 2;
        pub const GET_SURFACE_FEEDBACK: u16 = 3;
    }
    pub mod ev {
        pub const FORMAT: u16 = 0;
        pub const MODIFIER: u16 = 1;
    }
}

pub static ZWP_LINUX_BUFFER_PARAMS_V1: Interface = Interface {
    name: "zwp_linux_buffer_params_v1",
    version: 6,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "add", since: 1, destructor: false, args: &[Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }, Arg { name: "plane_idx", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "offset", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "stride", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "modifier_hi", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "modifier_lo", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "create", since: 1, destructor: false, args: &[Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "flags", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "create_immed", since: 2, destructor: false, args: &[Arg { name: "buffer_id", kind: Kind::NewId, nullable: false, interface: Some("wl_buffer") }, Arg { name: "width", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "height", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "format", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "flags", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "set_sampling_device", since: 6, destructor: false, args: &[Arg { name: "device", kind: Kind::Array, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "created", since: 1, destructor: false, args: &[Arg { name: "buffer", kind: Kind::NewId, nullable: false, interface: Some("wl_buffer") }] },
        Message { name: "failed", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_linux_buffer_params_v1`.
pub mod zwp_linux_buffer_params_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ADD: u16 = 1;
        pub const CREATE: u16 = 2;
        pub const CREATE_IMMED: u16 = 3;
        pub const SET_SAMPLING_DEVICE: u16 = 4;
    }
    pub mod ev {
        pub const CREATED: u16 = 0;
        pub const FAILED: u16 = 1;
    }
}

pub static ZWP_LINUX_DMABUF_FEEDBACK_V1: Interface = Interface {
    name: "zwp_linux_dmabuf_feedback_v1",
    version: 6,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "done", since: 1, destructor: false, args: &[] },
        Message { name: "format_table", since: 1, destructor: false, args: &[Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }, Arg { name: "size", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "main_device", since: 1, destructor: false, args: &[Arg { name: "device", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "tranche_done", since: 1, destructor: false, args: &[] },
        Message { name: "tranche_target_device", since: 1, destructor: false, args: &[Arg { name: "device", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "tranche_formats", since: 1, destructor: false, args: &[Arg { name: "indices", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "tranche_flags", since: 1, destructor: false, args: &[Arg { name: "flags", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_linux_dmabuf_feedback_v1`.
pub mod zwp_linux_dmabuf_feedback_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
    }
    pub mod ev {
        pub const DONE: u16 = 0;
        pub const FORMAT_TABLE: u16 = 1;
        pub const MAIN_DEVICE: u16 = 2;
        pub const TRANCHE_DONE: u16 = 3;
        pub const TRANCHE_TARGET_DEVICE: u16 = 4;
        pub const TRANCHE_FORMATS: u16 = 5;
        pub const TRANCHE_FLAGS: u16 = 6;
    }
}

pub static EXT_IDLE_NOTIFIER_V1: Interface = Interface {
    name: "ext_idle_notifier_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_idle_notification", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("ext_idle_notification_v1") }, Arg { name: "timeout", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }] },
        Message { name: "get_input_idle_notification", since: 2, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("ext_idle_notification_v1") }, Arg { name: "timeout", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `ext_idle_notifier_v1`.
pub mod ext_idle_notifier_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_IDLE_NOTIFICATION: u16 = 1;
        pub const GET_INPUT_IDLE_NOTIFICATION: u16 = 2;
    }
    pub mod ev {
    }
}

pub static EXT_IDLE_NOTIFICATION_V1: Interface = Interface {
    name: "ext_idle_notification_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "idled", since: 1, destructor: false, args: &[] },
        Message { name: "resumed", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `ext_idle_notification_v1`.
pub mod ext_idle_notification_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
    }
    pub mod ev {
        pub const IDLED: u16 = 0;
        pub const RESUMED: u16 = 1;
    }
}

pub static DASHOS_TEMA_V1: Interface = Interface {
    name: "dashos_tema_v1",
    version: 12,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "poner", since: 1, destructor: false, args: &[Arg { name: "color", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "oscuro", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "bloquear", since: 1, destructor: false, args: &[] },
        Message { name: "panel", since: 1, destructor: false, args: &[] },
        Message { name: "esquema", since: 2, destructor: false, args: &[Arg { name: "color", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "colores", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "cajas", since: 3, destructor: false, args: &[Arg { name: "ajuste", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "espacio", since: 4, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "estado", since: 5, destructor: false, args: &[Arg { name: "red", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "nivel", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "silencio", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "marca", since: 6, destructor: false, args: &[Arg { name: "superficie", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "derecha", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "alto", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "apilar", since: 7, destructor: false, args: &[Arg { name: "superficie", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "fondo", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "ventanas", since: 8, destructor: false, args: &[Arg { name: "ajuste", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "cursores", since: 9, destructor: false, args: &[Arg { name: "estilo", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "tamano", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "cursores_instalados", since: 9, destructor: false, args: &[Arg { name: "tamano", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "datos", kind: Kind::Fd, nullable: false, interface: None }, Arg { name: "largo", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "efectos", since: 11, destructor: false, args: &[Arg { name: "ajuste", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "panel_movil", since: 12, destructor: false, args: &[Arg { name: "superficie", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "ancho_min", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "alto_min", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "tema", since: 1, destructor: false, args: &[Arg { name: "color", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "oscuro", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "panel", since: 1, destructor: false, args: &[] },
        Message { name: "lanzador", since: 1, destructor: false, args: &[] },
        Message { name: "titulo", since: 1, destructor: false, args: &[Arg { name: "titulo", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "esquema", since: 2, destructor: false, args: &[Arg { name: "color", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "colores", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "cajas", since: 3, destructor: false, args: &[Arg { name: "ajuste", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "espacios", since: 4, destructor: false, args: &[Arg { name: "actual", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "ocupados", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "volumen", since: 4, destructor: false, args: &[Arg { name: "paso", kind: Kind::Int, nullable: false, interface: None }] },
        Message { name: "estado", since: 5, destructor: false, args: &[Arg { name: "red", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "nivel", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "silencio", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "fondos", since: 10, destructor: false, args: &[Arg { name: "salida", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "panel_movido", since: 12, destructor: false, args: &[Arg { name: "superficie", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }, Arg { name: "x", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "y", kind: Kind::Int, nullable: false, interface: None }, Arg { name: "ancho", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "alto", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "area_ancho", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "area_alto", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_tema_v1`.
pub mod dashos_tema_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const PONER: u16 = 1;
        pub const BLOQUEAR: u16 = 2;
        pub const PANEL: u16 = 3;
        pub const ESQUEMA: u16 = 4;
        pub const CAJAS: u16 = 5;
        pub const ESPACIO: u16 = 6;
        pub const ESTADO: u16 = 7;
        pub const MARCA: u16 = 8;
        pub const APILAR: u16 = 9;
        pub const VENTANAS: u16 = 10;
        pub const CURSORES: u16 = 11;
        pub const CURSORES_INSTALADOS: u16 = 12;
        pub const EFECTOS: u16 = 13;
        pub const PANEL_MOVIL: u16 = 14;
    }
    pub mod ev {
        pub const TEMA: u16 = 0;
        pub const PANEL: u16 = 1;
        pub const LANZADOR: u16 = 2;
        pub const TITULO: u16 = 3;
        pub const ESQUEMA: u16 = 4;
        pub const CAJAS: u16 = 5;
        pub const ESPACIOS: u16 = 6;
        pub const VOLUMEN: u16 = 7;
        pub const ESTADO: u16 = 8;
        pub const FONDOS: u16 = 9;
        pub const PANEL_MOVIDO: u16 = 10;
    }
}

pub static ZXDG_DECORATION_MANAGER_V1: Interface = Interface {
    name: "zxdg_decoration_manager_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_toplevel_decoration", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zxdg_toplevel_decoration_v1") }, Arg { name: "toplevel", kind: Kind::Object, nullable: false, interface: Some("xdg_toplevel") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `zxdg_decoration_manager_v1`.
pub mod zxdg_decoration_manager_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_TOPLEVEL_DECORATION: u16 = 1;
    }
    pub mod ev {
    }
}

pub static ZXDG_TOPLEVEL_DECORATION_V1: Interface = Interface {
    name: "zxdg_toplevel_decoration_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_mode", since: 1, destructor: false, args: &[Arg { name: "mode", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "unset_mode", since: 1, destructor: false, args: &[] },
    ],
    events: &[
        Message { name: "configure", since: 1, destructor: false, args: &[Arg { name: "mode", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `zxdg_toplevel_decoration_v1`.
pub mod zxdg_toplevel_decoration_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const SET_MODE: u16 = 1;
        pub const UNSET_MODE: u16 = 2;
    }
    pub mod ev {
        pub const CONFIGURE: u16 = 0;
    }
}

pub static ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1: Interface = Interface {
    name: "zwp_primary_selection_device_manager_v1",
    version: 1,
    requests: &[
        Message { name: "create_source", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zwp_primary_selection_source_v1") }] },
        Message { name: "get_device", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("zwp_primary_selection_device_v1") }, Arg { name: "seat", kind: Kind::Object, nullable: false, interface: Some("wl_seat") }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `zwp_primary_selection_device_manager_v1`.
pub mod zwp_primary_selection_device_manager_v1 {
    pub mod req {
        pub const CREATE_SOURCE: u16 = 0;
        pub const GET_DEVICE: u16 = 1;
        pub const DESTROY: u16 = 2;
    }
    pub mod ev {
    }
}

pub static ZWP_PRIMARY_SELECTION_DEVICE_V1: Interface = Interface {
    name: "zwp_primary_selection_device_v1",
    version: 1,
    requests: &[
        Message { name: "set_selection", since: 1, destructor: false, args: &[Arg { name: "source", kind: Kind::Object, nullable: true, interface: Some("zwp_primary_selection_source_v1") }, Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "data_offer", since: 1, destructor: false, args: &[Arg { name: "offer", kind: Kind::NewId, nullable: false, interface: Some("zwp_primary_selection_offer_v1") }] },
        Message { name: "selection", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Object, nullable: true, interface: Some("zwp_primary_selection_offer_v1") }] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_primary_selection_device_v1`.
pub mod zwp_primary_selection_device_v1 {
    pub mod req {
        pub const SET_SELECTION: u16 = 0;
        pub const DESTROY: u16 = 1;
    }
    pub mod ev {
        pub const DATA_OFFER: u16 = 0;
        pub const SELECTION: u16 = 1;
    }
}

pub static ZWP_PRIMARY_SELECTION_OFFER_V1: Interface = Interface {
    name: "zwp_primary_selection_offer_v1",
    version: 1,
    requests: &[
        Message { name: "receive", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "offer", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_primary_selection_offer_v1`.
pub mod zwp_primary_selection_offer_v1 {
    pub mod req {
        pub const RECEIVE: u16 = 0;
        pub const DESTROY: u16 = 1;
    }
    pub mod ev {
        pub const OFFER: u16 = 0;
    }
}

pub static ZWP_PRIMARY_SELECTION_SOURCE_V1: Interface = Interface {
    name: "zwp_primary_selection_source_v1",
    version: 1,
    requests: &[
        Message { name: "offer", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
    ],
    events: &[
        Message { name: "send", since: 1, destructor: false, args: &[Arg { name: "mime_type", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "fd", kind: Kind::Fd, nullable: false, interface: None }] },
        Message { name: "cancelled", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `zwp_primary_selection_source_v1`.
pub mod zwp_primary_selection_source_v1 {
    pub mod req {
        pub const OFFER: u16 = 0;
        pub const DESTROY: u16 = 1;
    }
    pub mod ev {
        pub const SEND: u16 = 0;
        pub const CANCELLED: u16 = 1;
    }
}

pub static DASHOS_COMMODITIES_V1: Interface = Interface {
    name: "dashos_commodities_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "registrar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("dashos_commodity_v1") }, Arg { name: "nombre", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "titulo", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "descripcion", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "vigilar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("dashos_exchange_v1") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `dashos_commodities_v1`.
pub mod dashos_commodities_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const REGISTRAR: u16 = 1;
        pub const VIGILAR: u16 = 2;
    }
    pub mod ev {
    }
}

pub static DASHOS_COMMODITY_V1: Interface = Interface {
    name: "dashos_commodity_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "atajo", since: 1, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "combinacion", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "quitar_atajo", since: 1, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "inactividad", since: 1, destructor: false, args: &[Arg { name: "segundos", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "oscurecer", since: 1, destructor: false, args: &[] },
        Message { name: "comportamiento", since: 1, destructor: false, args: &[Arg { name: "cual", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "activo", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "pulsado", since: 1, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "atajo_negado", since: 1, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "motivo", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "quien", kind: Kind::Str, nullable: false, interface: None }] },
        Message { name: "activo", since: 1, destructor: false, args: &[Arg { name: "si", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "ensenar", since: 1, destructor: false, args: &[] },
        Message { name: "quitar", since: 1, destructor: false, args: &[] },
        Message { name: "inactivo", since: 1, destructor: false, args: &[Arg { name: "si", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "retirado", since: 1, destructor: false, args: &[Arg { name: "permiso", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_commodity_v1`.
pub mod dashos_commodity_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ATAJO: u16 = 1;
        pub const QUITAR_ATAJO: u16 = 2;
        pub const INACTIVIDAD: u16 = 3;
        pub const OSCURECER: u16 = 4;
        pub const COMPORTAMIENTO: u16 = 5;
    }
    pub mod ev {
        pub const PULSADO: u16 = 0;
        pub const ATAJO_NEGADO: u16 = 1;
        pub const ACTIVO: u16 = 2;
        pub const ENSENAR: u16 = 3;
        pub const QUITAR: u16 = 4;
        pub const INACTIVO: u16 = 5;
        pub const RETIRADO: u16 = 6;
    }
}

pub static DASHOS_EXCHANGE_V1: Interface = Interface {
    name: "dashos_exchange_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "activar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "si", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "ensenar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "quitar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "ajuste", since: 1, destructor: false, args: &[Arg { name: "cual", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "valor", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "commodity", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "nombre", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "titulo", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "descripcion", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "programa", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "activa", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "atajo", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "combinacion", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "estado", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "fuera", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "ajuste", since: 1, destructor: false, args: &[Arg { name: "cual", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "valor", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "listo", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_exchange_v1`.
pub mod dashos_exchange_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ACTIVAR: u16 = 1;
        pub const ENSENAR: u16 = 2;
        pub const QUITAR: u16 = 3;
        pub const AJUSTE: u16 = 4;
    }
    pub mod ev {
        pub const COMMODITY: u16 = 0;
        pub const ATAJO: u16 = 1;
        pub const FUERA: u16 = 2;
        pub const AJUSTE: u16 = 3;
        pub const LISTO: u16 = 4;
    }
}

pub static DASHOS_MENUS_V1: Interface = Interface {
    name: "dashos_menus_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "menu", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("dashos_menu_v1") }, Arg { name: "superficie", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
        Message { name: "poner_sitio", since: 1, destructor: false, args: &[Arg { name: "sitio", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "barra", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("dashos_menus_barra_v1") }] },
    ],
    events: &[
        Message { name: "sitio", since: 1, destructor: false, args: &[Arg { name: "sitio", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_menus_v1`.
pub mod dashos_menus_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const MENU: u16 = 1;
        pub const PONER_SITIO: u16 = 2;
        pub const BARRA: u16 = 3;
    }
    pub mod ev {
        pub const SITIO: u16 = 0;
    }
}

pub static DASHOS_MENU_V1: Interface = Interface {
    name: "dashos_menu_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "poner", since: 1, destructor: false, args: &[Arg { name: "datos", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "abrir", since: 1, destructor: false, args: &[] },
    ],
    events: &[
        Message { name: "elegido", since: 1, destructor: false, args: &[Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_menu_v1`.
pub mod dashos_menu_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const PONER: u16 = 1;
        pub const ABRIR: u16 = 2;
    }
    pub mod ev {
        pub const ELEGIDO: u16 = 0;
    }
}

pub static DASHOS_MENUS_BARRA_V1: Interface = Interface {
    name: "dashos_menus_barra_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "elegir", since: 1, destructor: false, args: &[Arg { name: "generacion", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "numero", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "desplegado", since: 1, destructor: false, args: &[Arg { name: "abierto", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "menu", since: 1, destructor: false, args: &[Arg { name: "generacion", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "datos", kind: Kind::Array, nullable: false, interface: None }] },
        Message { name: "abrir", since: 1, destructor: false, args: &[] },
        Message { name: "cerrar", since: 1, destructor: false, args: &[] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_menus_barra_v1`.
pub mod dashos_menus_barra_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ELEGIR: u16 = 1;
        pub const DESPLEGADO: u16 = 2;
    }
    pub mod ev {
        pub const MENU: u16 = 0;
        pub const ABRIR: u16 = 1;
        pub const CERRAR: u16 = 2;
    }
}

pub static DASHOS_DOCK_V1: Interface = Interface {
    name: "dashos_dock_v1",
    version: 1,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "activar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "cerrar", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "lanzador", since: 1, destructor: false, args: &[] },
    ],
    events: &[
        Message { name: "ventana", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "programa", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "titulo", kind: Kind::Str, nullable: false, interface: None }, Arg { name: "espacio", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "salida", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "estado", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "fuera", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "hecho", since: 1, destructor: false, args: &[] },
        Message { name: "espacio", since: 1, destructor: false, args: &[Arg { name: "actual", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "volumen", since: 1, destructor: false, args: &[Arg { name: "nivel", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "silencio", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "tecla", kind: Kind::Uint, nullable: false, interface: None }] },
        Message { name: "bloq_mayus", since: 1, destructor: false, args: &[Arg { name: "activo", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `dashos_dock_v1`.
pub mod dashos_dock_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const ACTIVAR: u16 = 1;
        pub const CERRAR: u16 = 2;
        pub const LANZADOR: u16 = 3;
    }
    pub mod ev {
        pub const VENTANA: u16 = 0;
        pub const FUERA: u16 = 1;
        pub const HECHO: u16 = 2;
        pub const ESPACIO: u16 = 3;
        pub const VOLUMEN: u16 = 4;
        pub const BLOQ_MAYUS: u16 = 5;
    }
}

pub static WP_CURSOR_SHAPE_MANAGER_V1: Interface = Interface {
    name: "wp_cursor_shape_manager_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "get_pointer", since: 1, destructor: false, args: &[Arg { name: "cursor_shape_device", kind: Kind::NewId, nullable: false, interface: Some("wp_cursor_shape_device_v1") }, Arg { name: "pointer", kind: Kind::Object, nullable: false, interface: Some("wl_pointer") }] },
        Message { name: "get_tablet_tool_v2", since: 1, destructor: false, args: &[Arg { name: "cursor_shape_device", kind: Kind::NewId, nullable: false, interface: Some("wp_cursor_shape_device_v1") }, Arg { name: "tablet_tool", kind: Kind::Object, nullable: false, interface: Some("zwp_tablet_tool_v2") }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wp_cursor_shape_manager_v1`.
pub mod wp_cursor_shape_manager_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const GET_POINTER: u16 = 1;
        pub const GET_TABLET_TOOL_V2: u16 = 2;
    }
    pub mod ev {
    }
}

pub static WP_CURSOR_SHAPE_DEVICE_V1: Interface = Interface {
    name: "wp_cursor_shape_device_v1",
    version: 2,
    requests: &[
        Message { name: "destroy", since: 1, destructor: true, args: &[] },
        Message { name: "set_shape", since: 1, destructor: false, args: &[Arg { name: "serial", kind: Kind::Uint, nullable: false, interface: None }, Arg { name: "shape", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[

    ],
};

/// Los números de las peticiones y eventos de `wp_cursor_shape_device_v1`.
pub mod wp_cursor_shape_device_v1 {
    pub mod req {
        pub const DESTROY: u16 = 0;
        pub const SET_SHAPE: u16 = 1;
    }
    pub mod ev {
    }
}

pub static ORG_KDE_KWIN_SERVER_DECORATION_MANAGER: Interface = Interface {
    name: "org_kde_kwin_server_decoration_manager",
    version: 1,
    requests: &[
        Message { name: "create", since: 1, destructor: false, args: &[Arg { name: "id", kind: Kind::NewId, nullable: false, interface: Some("org_kde_kwin_server_decoration") }, Arg { name: "surface", kind: Kind::Object, nullable: false, interface: Some("wl_surface") }] },
    ],
    events: &[
        Message { name: "default_mode", since: 1, destructor: false, args: &[Arg { name: "mode", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `org_kde_kwin_server_decoration_manager`.
pub mod org_kde_kwin_server_decoration_manager {
    pub mod req {
        pub const CREATE: u16 = 0;
    }
    pub mod ev {
        pub const DEFAULT_MODE: u16 = 0;
    }
}

pub static ORG_KDE_KWIN_SERVER_DECORATION: Interface = Interface {
    name: "org_kde_kwin_server_decoration",
    version: 1,
    requests: &[
        Message { name: "release", since: 1, destructor: true, args: &[] },
        Message { name: "request_mode", since: 1, destructor: false, args: &[Arg { name: "mode", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
    events: &[
        Message { name: "mode", since: 1, destructor: false, args: &[Arg { name: "mode", kind: Kind::Uint, nullable: false, interface: None }] },
    ],
};

/// Los números de las peticiones y eventos de `org_kde_kwin_server_decoration`.
pub mod org_kde_kwin_server_decoration {
    pub mod req {
        pub const RELEASE: u16 = 0;
        pub const REQUEST_MODE: u16 = 1;
    }
    pub mod ev {
        pub const MODE: u16 = 0;
    }
}

/// Todas las interfaces, para buscarlas por nombre.
pub static INTERFACES: &[&Interface] = &[
    &WL_DISPLAY,
    &WL_REGISTRY,
    &WL_CALLBACK,
    &WL_COMPOSITOR,
    &WL_SHM_POOL,
    &WL_SHM,
    &WL_BUFFER,
    &WL_DATA_OFFER,
    &WL_DATA_SOURCE,
    &WL_DATA_DEVICE,
    &WL_DATA_DEVICE_MANAGER,
    &WL_SURFACE,
    &WL_SEAT,
    &WL_POINTER,
    &WL_KEYBOARD,
    &WL_TOUCH,
    &WL_OUTPUT,
    &WL_REGION,
    &WL_SUBCOMPOSITOR,
    &WL_SUBSURFACE,
    &WL_FIXES,
    &XDG_WM_BASE,
    &XDG_POSITIONER,
    &XDG_SURFACE,
    &XDG_TOPLEVEL,
    &XDG_POPUP,
    &ZWLR_LAYER_SHELL_V1,
    &ZWLR_LAYER_SURFACE_V1,
    &EXT_SESSION_LOCK_MANAGER_V1,
    &EXT_SESSION_LOCK_V1,
    &EXT_SESSION_LOCK_SURFACE_V1,
    &ZWP_LINUX_DMABUF_V1,
    &ZWP_LINUX_BUFFER_PARAMS_V1,
    &ZWP_LINUX_DMABUF_FEEDBACK_V1,
    &EXT_IDLE_NOTIFIER_V1,
    &EXT_IDLE_NOTIFICATION_V1,
    &DASHOS_TEMA_V1,
    &ZXDG_DECORATION_MANAGER_V1,
    &ZXDG_TOPLEVEL_DECORATION_V1,
    &ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1,
    &ZWP_PRIMARY_SELECTION_DEVICE_V1,
    &ZWP_PRIMARY_SELECTION_OFFER_V1,
    &ZWP_PRIMARY_SELECTION_SOURCE_V1,
    &DASHOS_COMMODITIES_V1,
    &DASHOS_COMMODITY_V1,
    &DASHOS_EXCHANGE_V1,
    &DASHOS_MENUS_V1,
    &DASHOS_MENU_V1,
    &DASHOS_MENUS_BARRA_V1,
    &DASHOS_DOCK_V1,
    &WP_CURSOR_SHAPE_MANAGER_V1,
    &WP_CURSOR_SHAPE_DEVICE_V1,
    &ORG_KDE_KWIN_SERVER_DECORATION_MANAGER,
    &ORG_KDE_KWIN_SERVER_DECORATION,
];
