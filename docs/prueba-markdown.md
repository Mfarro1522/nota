# Farola: guía visual de Markdown

Bienvenido a la guía de referencia del proyecto ficticio **Farola**, un gestor de notas y tareas para terminales marinas. Este documento reúne los elementos que el bloc de notas debe renderizar correctamente.

Puedes saltar directamente a la sección de [Casos límite](#casos-límite) o consultar la [especificación de CommonMark](https://commonmark.org/help/) en la web.

## Formato en línea

Un párrafo con **negrita**, *cursiva*, ***ambas a la vez***, ~~texto tachado~~, `código en línea` y una referencia a la función `main()` dentro de un párrafo más largo.

### Encabezado de nivel 3

Las rutas de configuración suelen usar la forma `farola.toml` y se validan al arrancar.

#### Encabezado de nivel 4

Los errores se escriben en la salida estándar de errores con el prefijo `error:`.

##### Encabezado de nivel 5

Puedes desactivar los colores con la variable `NO_COLOR=1`.

###### Encabezado de nivel 6

Detalle menor: el nivel seis se usa rara vez, pero debe verse diferenciado.

---

## Listas

- Viñeta de primer nivel
  - Viñeta de segundo nivel
    - Viñeta de tercer nivel
  - Otra viñeta de segundo nivel
- Segunda viñeta principal

Pasos para publicar una nota:

4. Revisar el borrador con `farola check`.
5. Sincronizar con el remoto mediante `farola push`.
6. Etiquetar la versión y avisar al equipo.

Lista de tareas pendientes:

- [x] Diseñar el esquema de datos
- [x] Escribir la documentación inicial
- [ ] Añadir exportación a PDF
- [ ] Revisar la accesibilidad de la interfaz

---

## Citas

> Las notas cortas se recuerdan mejor, pero las decisiones importantes merecen contexto.
>
> > Una cita anidada para resaltar una idea dentro de otra idea.
>
> Consideraciones del equipo:
>
> - Mantener los archivos pequeños
> - Revisar los enlaces antes de publicar
> - Cerrar cada sesión con un resumen

---

## Bloques de código

Ejemplo en Rust:

```rust
fn saludar(puerto: &str) -> String {
    format!("Bienvenido a farola, {puerto}")
}
```

Configuración en JSON:

```json
{
  "puerto": 8080,
  "tema": "oscuro",
  "idioma": "es"
}
```

Comandos de terminal:

```bash
farola init --nombre "bitácora" && farola sync --remoto origin --rama main --mensaje "Sincronización programada con opciones muy largas para probar el desplazamiento horizontal del bloque de código"
```

Bloque sin lenguaje, útil para salidas genéricas:

```
$ farola --version
farola 0.4.2
```

---

## Tablas

Tabla simple:

| Comando | Descripción |
| --- | --- |
| `farola init` | Crea un bloc nuevo |
| `farola sync` | Sincroniza con el remoto |

Tabla con alineaciones:

| Elemento | Estado | Prioridad |
| :--- | :---: | ---: |
| Bloc de notas | Estable | 120 |
| Exportación | Beta | 45 |
| Atajos | Estable | 10 |

Tabla ancha con totales:

| Módulo | Versión | Estado | Responsable | Cobertura | Dependencias | Notas |
| --- | --- | --- | --- | --- | --- | --- |
| Núcleo | `0.4.2` | **Estable** | Ana | 92 % | `serde` | Base del editor |
| Interfaz | `0.3.8` | **Beta** | Luis | 71 % | `iced` | Widget de Markdown |
| Sincronía | `0.2.1` | **Alpha** | Marta | 48 % | `reqwest` | Reintentos |
| **Total** | — | **3 módulos** | **Equipo** | **70 %** | — | **2 pendientes** |

---

## Acentos y caracteres especiales

En español usamos la eñe (ñ), tildes como á, é, í, ó y ú, diéresis como ü en pingüino, y signos de apertura: ¿Qué tal? ¡Todo listo! La flecha → indica el siguiente paso, igual que la del proyecto: → Publicar. También probamos símbolos como ©, €, ½ y el cangrejo 🦀, mascota oficiosa de Rust.

Este es un párrafo largo para comprobar cómo el widget ajusta el texto a varias líneas cuando la ventana no es muy ancha. Conviene que las líneas se partan de forma natural, respetando los espacios entre palabras y sin cortar palabras por la mitad, y que el texto mantenga un interlineado legible incluso cuando el contenido ocupa buena parte de la pantalla. Un párrafo así ayuda a detectar problemas de desbordamiento, saltos raros o márgenes desiguales en la vista formateada del bloc de notas.

---

## Casos límite

Esta línea termina con dos espacios para forzar un salto de línea.  
Y esta debería aparecer justo debajo.

Atajos de teclado con HTML en línea: pulsa <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>N</kbd> para crear una nota nueva.

![Diagrama de arquitectura de Farola: tres cajas conectadas](https://ejemplo.invalid/farola-arquitectura.png)

Una nota al pie de página para comprobar las referencias[^1].

[^1]: Esta nota al pie debe aparecer al final del documento o en su propio bloque según el renderizador.
