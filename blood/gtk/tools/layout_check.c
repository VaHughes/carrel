/* Has the C compiler confirm what src/abi.blood, src/own.blood and
 * src/callbacks.blood say of C by hand. It is done when it compiles:
 *
 *   cc -fsyntax-only -Wall -Werror layout_check.c $(pkg-config --cflags gtk4 webkitgtk-6.0 fontconfig)
 */
#include <fontconfig/fontconfig.h>
#include <gtk/gtk.h>
#include <webkit/webkit.h>

#define SIZE(type, bytes) _Static_assert(sizeof(type) == (bytes), #type)
#define AT(type, field, byte) _Static_assert(offsetof(type, field) == (byte), #type "." #field)
#define IS(a, ...) _Static_assert(__builtin_types_compatible_p(__typeof__(a), __VA_ARGS__), #a)

/* abi.blood */
SIZE(void *, 8);
SIZE(GdkRGBA, 16);
AT(GdkRGBA, red, 0); AT(GdkRGBA, green, 4); AT(GdkRGBA, blue, 8); AT(GdkRGBA, alpha, 12);
SIZE(graphene_point_t, 8);
SIZE(graphene_size_t, 8);
SIZE(graphene_rect_t, 16);
AT(graphene_rect_t, size, 8);
SIZE(GskRoundedRect, 48);
AT(GskRoundedRect, corner, 16);
_Static_assert(GSK_CORNER_TOP_LEFT == 0 && GSK_CORNER_TOP_RIGHT == 1 && GSK_CORNER_BOTTOM_RIGHT == 2 && GSK_CORNER_BOTTOM_LEFT == 3, "corners");
SIZE(GValue, 24);
SIZE(GTypeQuery, 24);
AT(GTypeQuery, type, 0); AT(GTypeQuery, type_name, 8); AT(GTypeQuery, class_size, 16); AT(GTypeQuery, instance_size, 20);
SIZE(GError, 16);
AT(GError, domain, 0); AT(GError, code, 4); AT(GError, message, 8);
SIZE(GType, 8);
SIZE(gboolean, 4);
_Static_assert(G_TYPE_NONE == 4 && G_TYPE_BOOLEAN == 20 && G_TYPE_INT == 24 && G_TYPE_STRING == 64 && G_TYPE_OBJECT == 80, "types");

/* raw.blood: the one place in a class that is written to. */
AT(GtkWidgetClass, snapshot, 320);

/* own.blood: what no GIR describes. */
IS(FcConfigAppFontAddFile, FcBool(FcConfig *, const FcChar8 *));
IS(gtk_alert_dialog_new, GtkAlertDialog *(const char *, ...));
IS(g_variant_new_fixed_array, GVariant *(const GVariantType *, gconstpointer, gsize, gsize));
IS(g_variant_get_fixed_array, gconstpointer(GVariant *, gsize *, gsize));
IS(g_variant_is_of_type, gboolean(GVariant *, const GVariantType *));
IS(jsc_value_new_functionv, JSCValue *(JSCContext *, const char *, GCallback, gpointer, GDestroyNotify, GType, guint, GType *));
IS(cairo_arc, void(cairo_t *, double, double, double, double, double));
IS(cairo_curve_to, void(cairo_t *, double, double, double, double, double, double));
IS(cairo_line_to, void(cairo_t *, double, double));
IS(cairo_move_to, void(cairo_t *, double, double));
IS(cairo_rectangle, void(cairo_t *, double, double, double, double));
IS(cairo_rotate, void(cairo_t *, double));
IS(cairo_scale, void(cairo_t *, double, double));
IS(cairo_translate, void(cairo_t *, double, double));
IS(pango_cairo_show_layout, void(cairo_t *, PangoLayout *));
IS(cairo_set_line_width, void(cairo_t *, double));
IS(cairo_set_line_cap, void(cairo_t *, cairo_line_cap_t));
IS(cairo_set_line_join, void(cairo_t *, cairo_line_join_t));
IS(cairo_set_source_rgba, void(cairo_t *, double, double, double, double));
SIZE(cairo_line_cap_t, 4);

/* callbacks.blood: what C calls. */
IS((GClosureNotify)0, void (*)(gpointer, GClosure *));
IS((GDestroyNotify)0, void (*)(gpointer));
IS((GSourceFunc)0, gboolean (*)(gpointer));
IS((GAsyncReadyCallback)0, void (*)(GObject *, GAsyncResult *, gpointer));
IS((GtkTickCallback)0, gboolean (*)(GtkWidget *, GdkFrameClock *, gpointer));
IS((GtkDrawingAreaDrawFunc)0, void (*)(GtkDrawingArea *, cairo_t *, int, int, gpointer));
IS((GtkCustomRequestModeFunc)0, GtkSizeRequestMode (*)(GtkWidget *));
IS((GtkCustomMeasureFunc)0, void (*)(GtkWidget *, GtkOrientation, int, int *, int *, int *, int *));
IS((GtkCustomAllocateFunc)0, void (*)(GtkWidget *, int, int, int));
IS((GClassInitFunc)0, void (*)(gpointer, gpointer));
IS((GInstanceInitFunc)0, void (*)(GTypeInstance *, gpointer));
IS(((GtkWidgetClass *)0)->snapshot, void (*)(GtkWidget *, GtkSnapshot *));
_Static_assert(GTK_LIST_TAB_ITEM == 1, "the tab behavior set by name");
SIZE(GtkOrientation, 4);
SIZE(WebKitPolicyDecisionType, 4);
SIZE(WebKitLoadEvent, 4);
SIZE(GFileMonitorEvent, 4);
_Static_assert(GTK_REDUCED_MOTION_REDUCE == 1, "the wish for less motion");
