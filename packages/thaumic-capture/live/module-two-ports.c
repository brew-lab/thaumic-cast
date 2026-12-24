/* A PulseAudio module for the live tests of the mute: gives the sink that its argument
 * names two ports, as a sound card has for speakers and headphones. Without a card no
 * sink has any. It needs the headers of PulseAudio's own source, of the same version:
 *
 *   gcc -shared -fPIC -DPACKAGE -DHAVE_ATOMIC_BUILTINS \
 *       -DPACKAGE_VERSION='"15.99.1"' -I<source>/src module-two-ports.c -o ports.so
 *
 * `linux.sh` loads it if THAUMIC_TEST_PORTS_MODULE names it. */


#include <pulsecore/device-port.h>
#include <pulsecore/namereg.h>
#include <pulsecore/sink.h>

int pa__init(pa_module *m);
const char *pa__get_version(void);

/* PulseAudio takes no module of another version. */
const char *pa__get_version(void) {
    return PACKAGE_VERSION;
}

static pa_device_port *add_port(pa_sink *sink, const char *name) {
    pa_device_port_new_data data;
    pa_device_port *port;

    pa_device_port_new_data_init(&data);
    pa_device_port_new_data_set_name(&data, name);
    pa_device_port_new_data_set_description(&data, name);
    pa_device_port_new_data_set_direction(&data, PA_DIRECTION_OUTPUT);
    port = pa_device_port_new(sink->core, &data, 0);
    pa_device_port_new_data_done(&data);
    pa_hashmap_put(sink->ports, port->name, port);
    return port;
}

/* The core does all else, such as what becomes of the mute. */
static int set_port(pa_sink *sink, pa_device_port *port) {
    return 0;
}

int pa__init(pa_module *m) {
    pa_sink *sink = pa_namereg_get(m->core, m->argument, PA_NAMEREG_SINK);

    if (!sink)
        return -1;
    sink->active_port = add_port(sink, "speakers");
    add_port(sink, "headphones");
    sink->set_port = set_port;
    return 0;
}
