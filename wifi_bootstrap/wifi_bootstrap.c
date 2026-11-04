// garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License

/* WIFI_INIT_CONFIG_DEFAULT() is a C macro, so it does not survive into the
 * Rust bindings -- only its documentation does. Hand-filling wifi_init_config_t
 * instead would mean copying ~25 Kconfig-derived numbers plus two internal
 * function tables into Rust, which is precisely what esp_wifi_init()'s own
 * documentation warns against:
 *
 *   "Always use WIFI_INIT_CONFIG_DEFAULT macro to initialize the configuration
 *    to default values, this can guarantee all the fields get correct value
 *    when more fields are added into wifi_init_config_t in future release."
 *
 * Four lines of C keeps that guarantee.
 *
 * The function was moisture_wifi_init_config_default while this lived in the
 * moisture repository; it is named for this one now, since every project that
 * brings WiFi up through raw FFI links the same four lines. */
#include "esp_wifi.h"

void garden_wifi_init_config_default(wifi_init_config_t *out)
{
    wifi_init_config_t defaults = WIFI_INIT_CONFIG_DEFAULT();
    *out = defaults;
}
