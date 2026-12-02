import java.io.File;
import java.io.InputStream;
import java.io.PrintWriter;
import java.lang.reflect.Array;
import java.lang.reflect.Method;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Properties;

public final class CreativeTabsDump {
	private static URLClassLoader loader;
	private static final Map<String, Integer> NAMES = new LinkedHashMap<>();
	private static final List<Integer> IDS = new ArrayList<>();

	public static void main(String[] args) throws Exception {
		String version = args[0];
		File jar = new File(args[1]);
		File libs = new File(args[2]);
		File out = new File(args[3]);
		boolean modern = Integer.parseInt(version.split("\\.")[1]) >= 14;
		List<URL> urls = new ArrayList<>();
		urls.add(jar.toURI().toURL());
		for (File file : libs.listFiles()) {
			if (file.getName().endsWith(".jar")) {
				urls.add(file.toURI().toURL());
			}
		}
		loader = new URLClassLoader(urls.toArray(new URL[0]), null);
		Thread.currentThread().setContextClassLoader(loader);
		if (modern) {
			prepareVersion();
			loader.loadClass("net.minecraft.server.Bootstrap").getMethod("bootStrap").invoke(null);
		} else {
			loader.loadClass("net.minecraft.init.Bootstrap").getMethod("register").invoke(null);
		}
		fixFlowers();
		fixIconArrays();
		Map<String, String> lang = language(modern);
		Class<?> tabClass = loader.loadClass(modern ? "net.minecraft.world.item.CreativeModeTab" : "net.minecraft.creativetab.CreativeTabs");
		Object[] tabs = null;
		for (var field : tabClass.getDeclaredFields()) {
			if (java.lang.reflect.Modifier.isStatic(field.getModifiers()) && field.getType().isArray() && field.getType().getComponentType() == tabClass) {
				field.setAccessible(true);
				tabs = (Object[]) field.get(null);
				break;
			}
		}
		StringBuilder json = new StringBuilder();
		StringBuilder tabJson = new StringBuilder();
		for (Object tab : tabs) {
			if (tab == null) {
				continue;
			}
			String key = modern ? langId(tab) : (String) call(tab, "getTabLabel");
			boolean top = (Boolean) call(tab, modern ? "isTopRow" : hasMethod(tab, "isTabInFirstRow") ? "isTabInFirstRow" : "isOnTopRow");
			int column = (Integer) call(tab, modern ? "getColumn" : hasMethod(tab, "getTabColumn") ? "getTabColumn" : "getColumn");
			Object iconStack = call(tab, modern ? "getIconItem" : hasMethod(tab, "getIconItemStack") ? "getIconItemStack" : "getIcon");
			boolean special = key.equals("search") || key.equals("inventory") || key.equals("hotbar");
			List<Object> list = new ArrayList<>();
			if (special) {
			} else if (modern) {
				Class<?> nonNull = loader.loadClass("net.minecraft.core.NonNullList");
				Object created = nonNull.getMethod("create").invoke(null);
				tabClass.getMethod("fillItemList", nonNull).invoke(tab, created);
				list = new ArrayList<>((java.util.Collection<?>) created);
			} else {
				Method display = null;
				for (Method method : tabClass.getMethods()) {
					if (method.getName().startsWith("displayAllRel") && method.getParameterCount() == 1) {
						display = method;
					}
				}
				Object target = display.getParameterTypes()[0].getName().endsWith("NonNullList")
					? loader.loadClass("net.minecraft.util.NonNullList").getMethod("create").invoke(null) : new ArrayList<>();
				display.invoke(tab, target);
				list = new ArrayList<>((java.util.Collection<?>) target);
			}
			String label = lang.getOrDefault("itemGroup." + key, key);
			if (tabJson.length() > 0) {
				tabJson.append(",\n");
			}
			tabJson.append("\t{\"key\":\"").append(key).append("\",\"name\":\"").append(escape(label)).append("\",\"top\":").append(top)
				.append(",\"column\":").append(column).append(",\"special\":").append(special).append(",\"icon\":").append(stack(iconStack, modern)).append(",\"items\":[");
			boolean first = true;
			for (Object stackObject : list) {
				String encoded = stack(stackObject, modern);
				if (encoded == null) {
					continue;
				}
				tabJson.append(first ? "" : ",").append(encoded);
				first = false;
			}
			tabJson.append("]}");
		}
		json.append("{\"version\":\"").append(version).append("\",\n\"names\":[");
		int index = 0;
		for (String name : NAMES.keySet()) {
			json.append(index++ == 0 ? "" : ",").append('"').append(name).append('"');
		}
		json.append("],\n\"ids\":").append(IDS).append(",\n\"tabs\":[\n").append(tabJson).append("\n]}\n");
		try (PrintWriter writer = new PrintWriter(out, StandardCharsets.UTF_8)) {
			writer.print(json);
		}
		System.err.println("wrote " + out + " tabs");
	}

	private static String stack(Object stack, boolean modern) throws Exception {
		if (stack == null) {
			return null;
		}
		Object item = call(stack, "getItem");
		if (item == null) {
			return null;
		}
		String name;
		int id;
		if (modern) {
			Class<?> registry = loader.loadClass("net.minecraft.core.Registry");
			Object itemRegistry = registry.getField("ITEM").get(null);
			name = String.valueOf(call(itemRegistry, "getKey", item));
			id = (Integer) call(itemRegistry, "getId", item);
		} else {
			Class<?> itemClass = loader.loadClass("net.minecraft.item.Item");
			id = (Integer) itemClass.getMethod("getIdFromItem", itemClass).invoke(null, item);
			Object itemRegistry = null;
			for (String field : new String[]{"itemRegistry", "REGISTRY"}) {
				try {
					itemRegistry = itemClass.getField(field).get(null);
					break;
				} catch (NoSuchFieldException ignored) {
				}
			}
			name = String.valueOf(call(itemRegistry, "getNameForObject", item));
		}
		Integer nameIndex = NAMES.get(name);
		if (nameIndex == null) {
			nameIndex = NAMES.size();
			NAMES.put(name, nameIndex);
			IDS.add(id);
		}
		int damage = (Integer) call(stack, modern ? "getDamageValue" : hasMethod(stack, "getItemDamage") ? "getItemDamage" : "getMetadata");
		Object tag = modern ? call(stack, "getTag") : call(stack, "getTagCompound");
		return "[" + nameIndex + "," + damage + (tag == null ? "" : ",\"" + escape(tag.toString()) + "\"") + "]";
	}

	private static void prepareVersion() throws Exception {
		Class<?> constants = loader.loadClass("net.minecraft.SharedConstants");
		for (Method method : constants.getMethods()) {
			if (method.getName().equals("tryDetectVersion")) {
				method.invoke(null);
				return;
			}
		}
		for (Method method : constants.getMethods()) {
			if (method.getName().equals("setVersion")) {
				method.invoke(null, loader.loadClass("net.minecraft.DetectedVersion").getField("BUILT_IN").get(null));
				return;
			}
		}
	}

	private static void fixIconArrays() throws Exception {
		try {
			Class<?> blockClass = loader.loadClass("net.minecraft.block.Block");
			Object registry = blockClass.getField("blockRegistry").get(null);
			for (Object block : (Iterable<?>) registry) {
				for (Class<?> type = block.getClass(); type != Object.class; type = type.getSuperclass()) {
					for (java.lang.reflect.Field field : type.getDeclaredFields()) {
						if (field.getType().isArray() && field.getType().getComponentType().getName().endsWith("IIcon") && !java.lang.reflect.Modifier.isStatic(field.getModifiers())) {
							field.setAccessible(true);
							if (field.get(block) == null) {
								int length = 1;
								for (java.lang.reflect.Field names : type.getDeclaredFields()) {
									if (java.lang.reflect.Modifier.isStatic(names.getModifiers()) && names.getType() == String[].class) {
										names.setAccessible(true);
										length = ((String[]) names.get(null)).length;
										break;
									}
								}
								field.set(block, Array.newInstance(field.getType().getComponentType(), length));
							}
						}
					}
				}
			}
		} catch (ClassNotFoundException | NoSuchFieldException ignored) {
		}
	}

	private static void fixFlowers() throws Exception {
		try {
			Class<?> flower = loader.loadClass("net.minecraft.block.BlockFlower");
			Class<?> blockClass = loader.loadClass("net.minecraft.block.Block");
			java.lang.reflect.Field icons = flower.getDeclaredField("field_149861_N");
			java.lang.reflect.Field kind = flower.getDeclaredField("field_149862_O");
			java.lang.reflect.Field names = flower.getDeclaredField("field_149860_M");
			icons.setAccessible(true);
			kind.setAccessible(true);
			names.setAccessible(true);
			Object registry = blockClass.getField("blockRegistry").get(null);
			for (Object block : (Iterable<?>) registry) {
				if (flower.isInstance(block)) {
					int count = ((String[][]) names.get(null))[(Integer) kind.get(block)].length;
					icons.set(block, Array.newInstance(icons.getType().getComponentType(), count));
				}
			}
		} catch (NoSuchFieldException | ClassNotFoundException ignored) {
		}
	}

	private static String langId(Object tab) throws Exception {
		if (hasMethod(tab, "getLangId")) {
			return (String) call(tab, "getLangId");
		}
		Object component = call(tab, "getDisplayName");
		return ((String) call(component, "getKey")).substring("itemGroup.".length());
	}

	private static boolean hasMethod(Object target, String name) {
		for (Method method : target.getClass().getMethods()) {
			if (method.getName().equals(name) && method.getParameterCount() == 0) {
				return true;
			}
		}
		return false;
	}

	private static Object call(Object target, String name, Object... arguments) throws Exception {
		for (Method method : target.getClass().getMethods()) {
			if (method.getName().equals(name) && method.getParameterCount() == arguments.length) {
				method.setAccessible(true);
				return method.invoke(target, arguments);
			}
		}
		throw new NoSuchMethodException(target.getClass() + "." + name);
	}

	private static Map<String, String> language(boolean modern) throws Exception {
		Map<String, String> lang = new LinkedHashMap<>();
		if (modern) {
			try (InputStream stream = loader.getResourceAsStream("assets/minecraft/lang/en_us.json")) {
				Class<?> parser = loader.loadClass("com.google.gson.JsonParser");
				Object root = parser.getMethod("parseReader", java.io.Reader.class).invoke(null, new java.io.InputStreamReader(stream, StandardCharsets.UTF_8));
				Object object = root.getClass().getMethod("getAsJsonObject").invoke(root);
				for (Object entry : (java.util.Set<?>) object.getClass().getMethod("entrySet").invoke(object)) {
					Map.Entry<?, ?> e = (Map.Entry<?, ?>) entry;
					Object value = e.getValue();
					lang.put((String) e.getKey(), (String) value.getClass().getMethod("getAsString").invoke(value));
				}
			}
		} else {
			try (InputStream stream = open("assets/minecraft/lang/en_US.lang", "assets/minecraft/lang/en_us.lang")) {
				Properties properties = new Properties();
				properties.load(new java.io.InputStreamReader(stream, StandardCharsets.UTF_8));
				for (String key : properties.stringPropertyNames()) {
					lang.put(key, properties.getProperty(key));
				}
			}
		}
		return lang;
	}

	private static InputStream open(String... names) {
		for (String name : names) {
			InputStream stream = loader.getResourceAsStream(name);
			if (stream != null) {
				return stream;
			}
		}
		throw new IllegalStateException("no language file");
	}

	private static String escape(String text) {
		return text.replace("\\", "\\\\").replace("\"", "\\\"");
	}
}
