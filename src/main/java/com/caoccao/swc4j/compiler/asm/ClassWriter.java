/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.asm;

import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.*;

/**
 * Simple bytecode class writer for generating JVM class files.
 * This is a minimal implementation to support basic class generation.
 */
public class ClassWriter {
    private static final int ACC_INTERFACE = 0x0200;
    private static final int ACC_STATIC = 0x0008;
    /**
     * The start of the names of accessors in Java.
     */
    private static final List<String> ACCESSOR_PREFIXES = List.of("can", "get", "has", "is", "set");
    private static final int MAGIC = 0xCAFEBABE;
    private static final int MAJOR_VERSION = 61; // Java 17
    /**
     * The largest size of the code of a method in bytes.
     */
    public static final int MAX_CODE_LENGTH = 65535;
    private static final int MAX_PARAMETER_SLOTS = 255;
    /**
     * The largest number that fits into two bytes.
     */
    private static final int MAX_U2 = 65535;
    private static final int MINOR_VERSION = 0;
    /**
     * The annotation with the names of the methods in the source code.
     */
    private static final String SOURCE_NAMES = "Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/SourceNames;";
    private final String className;
    private final ConstantPool constantPool;
    private final List<FieldInfo> fields = new ArrayList<>();
    private final List<String> interfaces = new ArrayList<>();
    private final List<MethodInfo> methods = new ArrayList<>();
    private final Set<String> nestMembers = new LinkedHashSet<>();
    private final Set<String> nullableParameters = new TreeSet<>();
    /**
     * The names that methods have in the source code, by the name in the class file.
     */
    private final Map<String, String> sourceNames = new TreeMap<>();
    private final String superClassName;
    private int accessFlags = 0x0021; // ACC_PUBLIC | ACC_SUPER (default)
    private String classSignature; // Generic signature for the class
    /**
     * The class that owns the nest, null if this class owns it.
     */
    private ClassWriter nestHost;
    private String sourceFileName;
    private boolean sourceClass;

    /**
     * Constructs a ClassWriter with the specified class name and default superclass (Object).
     *
     * @param className the internal name of the class to generate
     */
    public ClassWriter(String className) {
        this(className, ConstantJavaType.JAVA_LANG_OBJECT);
    }

    /**
     * Constructs a ClassWriter with the specified class name and superclass.
     *
     * @param className      the internal name of the class to generate
     * @param superClassName the internal name of the superclass
     */
    public ClassWriter(String className, String superClassName) {
        this.className = className;
        this.superClassName = superClassName;
        this.constantPool = new ConstantPool(className);
    }

    /**
     * Constructs a ClassWriter with the specified class name, superclass, and interfaces.
     *
     * @param className      the internal name of the class to generate
     * @param superClassName the internal name of the superclass
     * @param interfaces     the internal names of interfaces this class implements
     */
    public ClassWriter(String className, String superClassName, String[] interfaces) {
        this.className = className;
        this.superClassName = superClassName;
        this.constantPool = new ConstantPool(className);
        if (interfaces != null) {
            Collections.addAll(this.interfaces, interfaces);
        }
    }

    private static void checkLimit(String subject, int value, int limit, String unit) {
        if (value > limit) {
            throw new IllegalStateException(subject + " " + value + " " + unit + ", but the limit is " + limit);
        }
    }

    /**
     * Adds a method without code.
     *
     * @param accessFlags the access flags
     * @param name        the method name
     * @param descriptor  the method descriptor
     */
    public void addAbstractMethod(int accessFlags, String name, String descriptor) {
        addMethod(accessFlags, name, descriptor, null);
    }

    /**
     * Adds a field to the class.
     *
     * @param accessFlags the access flags for the field
     * @param name        the field name
     * @param descriptor  the field descriptor
     */
    public void addField(int accessFlags, String name, String descriptor) {
        if (fields.stream().anyMatch(field -> field.name.equals(name) && field.descriptor.equals(descriptor))) {
            throw new IllegalStateException("Duplicate field " + name + " in class " + className);
        }
        fields.add(new FieldInfo(accessFlags, name, descriptor));
    }

    /**
     * Adds an interface to the class.
     *
     * @param interfaceInternalName the internal name of the interface
     */
    public void addInterface(String interfaceInternalName) {
        interfaces.add(interfaceInternalName);
    }

    /**
     * Add a method.
     *
     * @param accessFlags        the access flags
     * @param name               the method name
     * @param descriptor         the method descriptor
     * @param methodCode         the final code of the method, null for an abstract method
     * @throws IllegalStateException if the method exists or exceeds a limit of the class file format
     */
    public void addMethod(
            int accessFlags,
            String name,
            String descriptor,
            MethodCode methodCode) {
        if (hasMethod(name, descriptor)) {
            throw new IllegalStateException("Duplicate method "
                    + TypeConversionUtils.toMethodText(name, descriptor) + " in class " + className);
        }
        int parameterSlots = (accessFlags & ACC_STATIC) == 0 ? 1 : 0;
        for (String parameterDescriptor : ScoreUtils.parseParameterDescriptors(descriptor)) {
            parameterSlots += VerificationType.fromDescriptor(parameterDescriptor).isCategory2() ? 2 : 1;
        }
        checkLimit("The parameters of method " + name + " take", parameterSlots, MAX_PARAMETER_SLOTS, "slots");
        if (methodCode != null) {
            if (methodCode.code().length == 0) {
                throw new IllegalStateException("Method " + name + " has no code");
            }
            checkLimit("The code of method " + name + " has", methodCode.code().length, MAX_CODE_LENGTH, "bytes");
            checkLimit("The operand stack of method " + name + " takes", methodCode.maxStack(), MAX_U2, "slots");
            checkLimit("The local variables of method " + name + " take", methodCode.maxLocals(), MAX_U2, "slots");
        }
        methods.add(new MethodInfo(accessFlags, name, descriptor, methodCode));
    }

    /**
     * Add the name that a method has in the source code.
     *
     * @param name           the name in the class file
     * @param parameterCount the number of parameters
     * @param kind           the kind of the member
     * @param sourceName     the name of the member
     * @param isOptional     true if an object does not have to have the member
     */
    public void addSourceName(
            String name, int parameterCount, SourceNameKind kind, String sourceName, boolean isOptional) {
        sourceNames.putIfAbsent(name + ";" + parameterCount,
                kind.symbol + ";" + JvmNameUtils.encode(sourceName) + (isOptional ? ";?" : ""));
    }

    /** Record nullable parameter positions separately for each overload. */
    public void addNullableParameters(String name, String descriptor, Set<Integer> positions) {
        for (int position : positions) {
            nullableParameters.add(name + ";" + descriptor + ";" + position);
        }
    }

    /**
     * Gets the class name.
     *
     * @return the internal name of the class
     */
    public String getClassName() {
        return className;
    }

    /**
     * Gets the constant pool for this class.
     *
     * @return the constant pool
     */
    public ConstantPool getConstantPool() {
        return constantPool;
    }

    /** Identify user classes for structural casts even when no member needs a name mapping. */
    public void markSourceClass() {
        sourceClass = true;
    }

    /**
     * Get the names that the methods of the class have in the source code, which the runtime needs if the name in the class
     * file is another one or looks like the name of an accessor.
     *
     * @return the names, or null if the names in the class file of a class are clear
     */
    private List<String> getSourceNames() {
        List<String> names = new ArrayList<>();
        boolean isUnclear = isInterface() || sourceClass || !nullableParameters.isEmpty();
        for (MethodInfo method : methods) {
            if ((method.accessFlags & ACC_STATIC) != 0 || method.name.startsWith("<")) {
                continue;
            }
            isUnclear |= ACCESSOR_PREFIXES.stream().anyMatch(method.name::startsWith);
            String key = method.name + ";" + ScoreUtils.parseParameterDescriptors(method.descriptor).size();
            String sourceName = sourceNames.get(key);
            if (sourceName != null) {
                names.add(key + ";" + sourceName);
            }
        }
        return isUnclear || !names.isEmpty() ? names : null;
    }

    /**
     * Has the class a method already.
     *
     * @param name       the name
     * @param descriptor the descriptor
     * @return true : yes, false : no
     */
    public boolean hasMethod(String name, String descriptor) {
        return methods.stream().anyMatch(method -> method.name.equals(name) && method.descriptor.equals(descriptor));
    }

    /**
     * Is the type an interface.
     *
     * @return true : yes, false : no
     */
    public boolean isInterface() {
        return (accessFlags & ACC_INTERFACE) != 0;
    }

    /**
     * Join the nest of another class, whose private members this class can use then.
     *
     * @param outerClassWriter the class writer of the other class
     */
    public void joinNest(ClassWriter outerClassWriter) {
        nestHost = outerClassWriter.nestHost == null ? outerClassWriter : outerClassWriter.nestHost;
        nestHost.nestMembers.add(className);
    }

    /**
     * Sets the access flags for the class.
     *
     * @param accessFlags the access flags (e.g., ACC_PUBLIC, ACC_INTERFACE)
     */
    public void setAccessFlags(int accessFlags) {
        this.accessFlags = accessFlags;
    }

    /**
     * Sets the generic signature for the class.
     * For generic interfaces, this would be something like: {@code <T:Ljava/lang/Object;>Ljava/lang/Object;}
     *
     * @param signature the generic signature
     */
    public void setClassSignature(String signature) {
        this.classSignature = signature;
    }

    /**
     * Set the name of the source file, which a stack trace shows together with the line numbers.
     *
     * @param sourceFileName the name
     */
    public void setSourceFileName(String sourceFileName) {
        this.sourceFileName = sourceFileName;
    }

    /**
     * Generate the class file as a byte array.
     *
     * @return the class file bytes
     * @throws IOException if an I/O error occurs
     */
    public byte[] toByteArray() throws IOException {
        // The constant pool is complete only after everything else is written
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        writeBody(new DataOutputStream(body));
        ByteArrayOutputStream classFile = new ByteArrayOutputStream();
        DataOutputStream out = new DataOutputStream(classFile);
        out.writeInt(MAGIC);
        out.writeShort(MINOR_VERSION);
        out.writeShort(MAJOR_VERSION);
        constantPool.write(out);
        body.writeTo(out);
        return classFile.toByteArray();
    }

    private void writeAttribute(DataOutputStream out, String name, AttributeWriter attributeWriter) throws IOException {
        ByteArrayOutputStream attribute = new ByteArrayOutputStream();
        attributeWriter.write(new DataOutputStream(attribute));
        out.writeShort(constantPool.addUtf8(name));
        out.writeInt(attribute.size());
        attribute.writeTo(out);
    }

    private void writeBody(DataOutputStream out) throws IOException {
        out.writeShort(accessFlags);
        out.writeShort(constantPool.addClass(className));
        out.writeShort(constantPool.addClass(superClassName));
        out.writeShort(interfaces.size());
        for (String interfaceName : interfaces) {
            out.writeShort(constantPool.addClass(interfaceName));
        }
        checkLimit("Class " + className + " has", fields.size(), MAX_U2, "fields");
        out.writeShort(fields.size());
        for (FieldInfo field : fields) {
            out.writeShort(field.accessFlags);
            out.writeShort(constantPool.addUtf8(field.name));
            out.writeShort(constantPool.addUtf8(field.descriptor));
            out.writeShort(0); // no attributes
        }
        checkLimit("Class " + className + " has", methods.size(), MAX_U2, "methods");
        out.writeShort(methods.size());
        for (MethodInfo method : methods) {
            writeMethod(out, method);
        }
        List<String> names = getSourceNames();
        out.writeShort((classSignature == null ? 0 : 1) + (names == null ? 0 : 1) + (nestHost == null ? 0 : 1)
                + (nestMembers.isEmpty() ? 0 : 1) + (sourceFileName == null ? 0 : 1));
        if (sourceFileName != null) {
            writeAttribute(out, "SourceFile", attribute -> attribute.writeShort(constantPool.addUtf8(sourceFileName)));
        }
        if (classSignature != null) {
            writeAttribute(out, "Signature", attribute -> attribute.writeShort(constantPool.addUtf8(classSignature)));
        }
        if (names != null) {
            writeAttribute(out, "RuntimeVisibleAnnotations", attribute -> {
                attribute.writeShort(1);
                attribute.writeShort(constantPool.addUtf8(SOURCE_NAMES));
                attribute.writeShort(nullableParameters.isEmpty() ? 1 : 2);
                writeStrings(attribute, "value", names);
                if (!nullableParameters.isEmpty()) {
                    writeStrings(attribute, "nullableParameters", nullableParameters);
                }
            });
        }
        if (nestHost != null) {
            writeAttribute(out, "NestHost", attribute -> attribute.writeShort(constantPool.addClass(nestHost.className)));
        }
        if (!nestMembers.isEmpty()) {
            writeAttribute(out, "NestMembers", attribute -> {
                attribute.writeShort(nestMembers.size());
                for (String nestMember : nestMembers) {
                    attribute.writeShort(constantPool.addClass(nestMember));
                }
            });
        }
    }

    private void writeCode(DataOutputStream out, MethodInfo method) throws IOException {
        MethodCode methodCode = method.methodCode;
        out.writeShort(methodCode.maxStack());
        out.writeShort(methodCode.maxLocals());
        out.writeInt(methodCode.code().length);
        out.write(methodCode.code());
        out.writeShort(methodCode.exceptionTable().size());
        for (ExceptionTableEntry entry : methodCode.exceptionTable()) {
            out.writeShort(entry.startPc);
            out.writeShort(entry.endPc);
            out.writeShort(entry.handlerPc);
            out.writeShort(entry.catchType);
        }
        out.writeShort((methodCode.stackMapTable().isEmpty() ? 0 : 1)
                + (methodCode.lineNumbers().isEmpty() ? 0 : 1)
                + (methodCode.localVariables().isEmpty() ? 0 : 1));
        if (!methodCode.stackMapTable().isEmpty()) {
            writeAttribute(out, "StackMapTable", attribute -> {
                attribute.writeShort(methodCode.stackMapTable().size());
                for (StackMapEntry entry : methodCode.stackMapTable()) {
                    attribute.writeByte(255); // full_frame
                    attribute.writeShort(entry.offsetDelta);
                    writeVerificationTypes(attribute, entry.locals);
                    writeVerificationTypes(attribute, entry.stack);
                }
            });
        }
        if (!methodCode.lineNumbers().isEmpty()) {
            writeAttribute(out, "LineNumberTable", attribute -> {
                attribute.writeShort(methodCode.lineNumbers().size());
                for (LineNumberEntry entry : methodCode.lineNumbers()) {
                    attribute.writeShort(entry.startPc);
                    attribute.writeShort(entry.lineNumber);
                }
            });
        }
        if (!methodCode.localVariables().isEmpty()) {
            writeAttribute(out, "LocalVariableTable", attribute -> {
                attribute.writeShort(methodCode.localVariables().size());
                for (LocalVariableEntry entry : methodCode.localVariables()) {
                    attribute.writeShort(entry.startPc);
                    attribute.writeShort(entry.length);
                    attribute.writeShort(constantPool.addUtf8(entry.name));
                    attribute.writeShort(constantPool.addUtf8(entry.descriptor));
                    attribute.writeShort(entry.index);
                }
            });
        }
    }

    private void writeMethod(DataOutputStream out, MethodInfo method) throws IOException {
        out.writeShort(method.accessFlags);
        out.writeShort(constantPool.addUtf8(method.name));
        out.writeShort(constantPool.addUtf8(method.descriptor));
        if (method.methodCode == null) {
            out.writeShort(0);
        } else {
            out.writeShort(1);
            writeAttribute(out, "Code", attribute -> writeCode(attribute, method));
        }
    }

    private void writeStrings(DataOutputStream out, String name, Collection<String> values) throws IOException {
        checkLimit("Annotation " + name + " has", values.size(), MAX_U2, "values");
        out.writeShort(constantPool.addUtf8(name));
        out.writeByte('[');
        out.writeShort(values.size());
        for (String value : values) {
            out.writeByte('s');
            out.writeShort(constantPool.addUtf8(value));
        }
    }

    private void writeVerificationTypes(DataOutputStream out, List<VerificationType> types) throws IOException {
        out.writeShort(types.size());
        for (VerificationType type : types) {
            out.writeByte(type.getTag());
            if (type.getTag() == VerificationType.TAG_OBJECT) {
                out.writeShort(constantPool.addClass(type.getClassName()));
            } else if (type.getTag() == VerificationType.TAG_UNINITIALIZED) {
                out.writeShort(type.getOffset());
            }
        }
    }

    /**
     * The kinds of members that a method of a class file stands for.
     */
    public enum SourceNameKind {
        /**
         * The getter or the setter of a property.
         */
        ACCESSOR("a"),
        /**
         * The accessor of an index signature.
         */
        INDEX("i"),
        /**
         * A method.
         */
        METHOD("m");

        private final String symbol;

        SourceNameKind(String symbol) {
            this.symbol = symbol;
        }

        /**
         * Get the symbol of the kind in the names of a class.
         *
         * @return the symbol
         */
        public String getSymbol() {
            return symbol;
        }
    }

    @FunctionalInterface
    private interface AttributeWriter {
        void write(DataOutputStream out) throws IOException;
    }

    /**
     * Represents the constant pool section of a class file.
     * The constant pool stores various types of constants used by the class.
     */
    public static class ConstantPool {
        private final Map<String, Integer> classCache = new HashMap<>();
        private final String className;
        private final List<Object> constants = new ArrayList<>();
        private final Map<Double, Integer> doubleCache = new HashMap<>();
        private final Map<Float, Integer> floatCache = new HashMap<>();
        private final Map<Integer, Integer> integerCache = new HashMap<>();
        private final Map<Long, Integer> longCache = new HashMap<>();
        private final Map<String, Integer> methodRefCache = new HashMap<>();
        private final Map<String, Integer> nameAndTypeCache = new HashMap<>();
        private final Map<String, Integer> stringCache = new HashMap<>();
        private final Map<String, Integer> utf8Cache = new HashMap<>();

        /**
         * Constructs a new ConstantPool with index 0 reserved.
         *
         * @param className the internal name of the class for messages
         */
        public ConstantPool(String className) {
            this.className = className;
            // Index 0 is reserved
            constants.add(null);
        }

        /**
         * Add an entry. The instructions cannot refer to an entry above the limit, so it is checked immediately.
         */
        private void add(Object constant) {
            constants.add(constant);
            checkLimit("The constant pool of class " + className + " has", constants.size(), MAX_U2, "entries");
        }

        /**
         * Adds a class reference to the constant pool.
         *
         * @param className the internal name of the class
         * @return the constant pool index of the class reference
         */
        public int addClass(String className) {
            return classCache.computeIfAbsent(className, c -> {
                int nameIndex = addUtf8(c);
                int index = constants.size();
                add(new ClassInfo(nameIndex));
                return index;
            });
        }

        /**
         * Adds a double constant to the constant pool.
         *
         * @param value the double value
         * @return the constant pool index of the double constant
         */
        public int addDouble(double value) {
            return doubleCache.computeIfAbsent(value, v -> {
                int index = constants.size();
                add(new DoubleInfo(v));
                // Double and Long constants take two slots in the constant pool
                add(null);
                return index;
            });
        }

        /**
         * Adds a field reference to the constant pool.
         *
         * @param className  the internal name of the class containing the field
         * @param fieldName  the name of the field
         * @param descriptor the field descriptor
         * @return the constant pool index of the field reference
         */
        public int addFieldRef(String className, String fieldName, String descriptor) {
            String key = "field:" + className + "." + fieldName + ":" + descriptor;
            return methodRefCache.computeIfAbsent(key, k -> {
                int classIndex = addClass(className);
                int nameAndTypeIndex = addNameAndType(fieldName, descriptor);
                int index = constants.size();
                add(new FieldRefInfo(classIndex, nameAndTypeIndex));
                return index;
            });
        }

        /**
         * Adds a float constant to the constant pool.
         *
         * @param value the float value
         * @return the constant pool index of the float constant
         */
        public int addFloat(float value) {
            return floatCache.computeIfAbsent(value, v -> {
                int index = constants.size();
                add(new FloatInfo(v));
                return index;
            });
        }

        /**
         * Adds an integer constant to the constant pool.
         *
         * @param value the integer value
         * @return the constant pool index of the integer constant
         */
        public int addInteger(int value) {
            return integerCache.computeIfAbsent(value, v -> {
                int index = constants.size();
                add(new IntegerInfo(v));
                return index;
            });
        }

        /**
         * Adds an interface method reference to the constant pool.
         *
         * @param interfaceName the internal name of the interface
         * @param methodName    the name of the method
         * @param descriptor    the method descriptor
         * @return the constant pool index of the interface method reference
         */
        public int addInterfaceMethodRef(String interfaceName, String methodName, String descriptor) {
            String key = "interface:" + interfaceName + "." + methodName + ":" + descriptor;
            return methodRefCache.computeIfAbsent(key, k -> {
                int classIndex = addClass(interfaceName);
                int nameAndTypeIndex = addNameAndType(methodName, descriptor);
                int index = constants.size();
                add(new InterfaceMethodRefInfo(classIndex, nameAndTypeIndex));
                return index;
            });
        }

        /**
         * Adds a long constant to the constant pool.
         *
         * @param value the long value
         * @return the constant pool index of the long constant
         */
        public int addLong(long value) {
            return longCache.computeIfAbsent(value, v -> {
                int index = constants.size();
                add(new LongInfo(v));
                // Double and Long constants take two slots in the constant pool
                add(null);
                return index;
            });
        }

        /**
         * Adds a method reference to the constant pool.
         *
         * @param className  the internal name of the class containing the method
         * @param methodName the name of the method
         * @param descriptor the method descriptor
         * @return the constant pool index of the method reference
         */
        public int addMethodRef(String className, String methodName, String descriptor) {
            String key = className + "." + methodName + ":" + descriptor;
            return methodRefCache.computeIfAbsent(key, k -> {
                int classIndex = addClass(className);
                int nameAndTypeIndex = addNameAndType(methodName, descriptor);
                int index = constants.size();
                add(new MethodRefInfo(classIndex, nameAndTypeIndex));
                return index;
            });
        }

        /**
         * Adds a name and type descriptor to the constant pool.
         *
         * @param name       the name
         * @param descriptor the type descriptor
         * @return the constant pool index of the name and type entry
         */
        public int addNameAndType(String name, String descriptor) {
            String key = name + ":" + descriptor;
            return nameAndTypeCache.computeIfAbsent(key, k -> {
                int nameIndex = addUtf8(name);
                int descriptorIndex = addUtf8(descriptor);
                int index = constants.size();
                add(new NameAndTypeInfo(nameIndex, descriptorIndex));
                return index;
            });
        }

        /**
         * Adds a string constant to the constant pool.
         *
         * @param value the string value
         * @return the constant pool index of the string constant
         */
        public int addString(String value) {
            return stringCache.computeIfAbsent(value, v -> {
                int utf8Index = addUtf8(v);
                int index = constants.size();
                add(new StringInfo(utf8Index));
                return index;
            });
        }

        /**
         * Adds a UTF8 string to the constant pool.
         *
         * @param value the UTF8 string value
         * @return the constant pool index of the UTF8 entry
         */
        public int addUtf8(String value) {
            return utf8Cache.computeIfAbsent(value, v -> {
                int index = constants.size();
                add(new Utf8Info(v));
                return index;
            });
        }

        /**
         * Get the class name for a class reference at the given constant pool index.
         * This looks up the class info, then the UTF8 name.
         *
         * @param index the constant pool index of the class ref
         * @return the class name string, or null if not found or not a class ref
         */
        public String getClassName(int index) {
            if (index <= 0 || index >= constants.size()) {
                return null;
            }
            Object constant = constants.get(index);
            if (constant instanceof ClassInfo classInfo) {
                int nameIndex = classInfo.nameIndex;
                if (nameIndex <= 0 || nameIndex >= constants.size()) {
                    return null;
                }
                Object name = constants.get(nameIndex);
                if (name instanceof Utf8Info utf8) {
                    return utf8.value;
                }
            }
            return null;
        }

        /**
         * Get the type of constant at the given index for stack map verification.
         * Returns: 'I' for Integer, 'F' for Float, 'J' for Long, 'D' for Double,
         * 'S' for String, 'C' for Class, 'O' for other/unknown.
         *
         * @param index the constant pool index
         * @return a character indicating the constant type
         */
        public char getConstantType(int index) {
            if (index <= 0 || index >= constants.size()) {
                return 'O'; // Unknown
            }
            Object constant = constants.get(index);
            if (constant instanceof IntegerInfo) {
                return 'I';
            } else if (constant instanceof FloatInfo) {
                return 'F';
            } else if (constant instanceof LongInfo) {
                return 'J';
            } else if (constant instanceof DoubleInfo) {
                return 'D';
            } else if (constant instanceof StringInfo) {
                return 'S';
            } else if (constant instanceof ClassInfo) {
                return 'C';
            }
            return 'O'; // Other/unknown
        }

        /**
         * Get the field descriptor for a field reference at the given constant pool index.
         * This looks up the field ref, then the name and type, then the UTF8 descriptor.
         *
         * @param index the constant pool index of the field ref
         * @return the field descriptor string, or null if not found or not a field ref
         */
        public String getFieldDescriptor(int index) {
            if (index <= 0 || index >= constants.size()) {
                return null;
            }
            Object constant = constants.get(index);
            int nameAndTypeIndex;
            if (constant instanceof FieldRefInfo fieldRef) {
                nameAndTypeIndex = fieldRef.nameAndTypeIndex;
            } else {
                return null;
            }
            if (nameAndTypeIndex <= 0 || nameAndTypeIndex >= constants.size()) {
                return null;
            }
            Object nameAndType = constants.get(nameAndTypeIndex);
            if (nameAndType instanceof NameAndTypeInfo natInfo) {
                int descriptorIndex = natInfo.descriptorIndex;
                if (descriptorIndex <= 0 || descriptorIndex >= constants.size()) {
                    return null;
                }
                Object descriptor = constants.get(descriptorIndex);
                if (descriptor instanceof Utf8Info utf8) {
                    return utf8.value;
                }
            }
            return null;
        }

        /**
         * Get the method descriptor for a method reference at the given constant pool index.
         * This looks up the method/interface method ref, then the name and type, then the UTF8 descriptor.
         *
         * @param index the constant pool index of the method ref
         * @return the method descriptor string, or null if not found or not a method ref
         */
        public String getMethodDescriptor(int index) {
            if (index <= 0 || index >= constants.size()) {
                return null;
            }
            Object constant = constants.get(index);
            int nameAndTypeIndex;
            if (constant instanceof MethodRefInfo methodRef) {
                nameAndTypeIndex = methodRef.nameAndTypeIndex;
            } else if (constant instanceof InterfaceMethodRefInfo interfaceMethodRef) {
                nameAndTypeIndex = interfaceMethodRef.nameAndTypeIndex;
            } else {
                return null;
            }
            if (nameAndTypeIndex <= 0 || nameAndTypeIndex >= constants.size()) {
                return null;
            }
            Object nameAndType = constants.get(nameAndTypeIndex);
            if (nameAndType instanceof NameAndTypeInfo natInfo) {
                int descriptorIndex = natInfo.descriptorIndex;
                if (descriptorIndex <= 0 || descriptorIndex >= constants.size()) {
                    return null;
                }
                Object descriptor = constants.get(descriptorIndex);
                if (descriptor instanceof Utf8Info utf8) {
                    return utf8.value;
                }
            }
            return null;
        }

        /**
         * Get the name of a method from a method reference.
         *
         * @param index the constant pool index of the method reference
         * @return the name, or null if the index is no method reference
         */
        public String getMethodName(int index) {
            Object constant = index > 0 && index < constants.size() ? constants.get(index) : null;
            int nameAndTypeIndex;
            if (constant instanceof MethodRefInfo methodRef) {
                nameAndTypeIndex = methodRef.nameAndTypeIndex;
            } else if (constant instanceof InterfaceMethodRefInfo interfaceMethodRef) {
                nameAndTypeIndex = interfaceMethodRef.nameAndTypeIndex;
            } else {
                return null;
            }
            NameAndTypeInfo nameAndType = (NameAndTypeInfo) constants.get(nameAndTypeIndex);
            return ((Utf8Info) constants.get(nameAndType.nameIndex)).value;
        }

        /**
         * Write.
         *
         * @param out the out
         * @throws IOException the io exception
         */
        void write(DataOutputStream out) throws IOException {
                out.writeShort(constants.size());
            for (int i = 1; i < constants.size(); i++) {
                Object constant = constants.get(i);
                if (constant instanceof Utf8Info utf8) {
                    out.writeByte(1); // CONSTANT_Utf8
                    out.writeUTF(utf8.value);
                } else if (constant instanceof ClassInfo classInfo) {
                    out.writeByte(7); // CONSTANT_Class
                    out.writeShort(classInfo.nameIndex);
                } else if (constant instanceof StringInfo stringInfo) {
                    out.writeByte(8); // CONSTANT_String
                    out.writeShort(stringInfo.utf8Index);
                } else if (constant instanceof NameAndTypeInfo nameAndType) {
                    out.writeByte(12); // CONSTANT_NameAndType
                    out.writeShort(nameAndType.nameIndex);
                    out.writeShort(nameAndType.descriptorIndex);
                } else if (constant instanceof FieldRefInfo fieldRef) {
                    out.writeByte(9); // CONSTANT_Fieldref
                    out.writeShort(fieldRef.classIndex);
                    out.writeShort(fieldRef.nameAndTypeIndex);
                } else if (constant instanceof MethodRefInfo methodRef) {
                    out.writeByte(10); // CONSTANT_Methodref
                    out.writeShort(methodRef.classIndex);
                    out.writeShort(methodRef.nameAndTypeIndex);
                } else if (constant instanceof InterfaceMethodRefInfo interfaceMethodRef) {
                    out.writeByte(11); // CONSTANT_InterfaceMethodref
                    out.writeShort(interfaceMethodRef.classIndex);
                    out.writeShort(interfaceMethodRef.nameAndTypeIndex);
                } else if (constant instanceof IntegerInfo integerInfo) {
                    out.writeByte(3); // CONSTANT_Integer
                    out.writeInt(integerInfo.value);
                } else if (constant instanceof FloatInfo floatInfo) {
                    out.writeByte(4); // CONSTANT_Float
                    out.writeFloat(floatInfo.value);
                } else if (constant instanceof DoubleInfo doubleInfo) {
                    out.writeByte(6); // CONSTANT_Double
                    out.writeDouble(doubleInfo.value);
                    i++; // Skip the next slot as double takes 2 slots
                } else if (constant instanceof LongInfo longInfo) {
                    out.writeByte(5); // CONSTANT_Long
                    out.writeLong(longInfo.value);
                    i++; // Skip the next slot as long takes 2 slots
                } else if (constant == null) {
                    // Skip null entries (used for double/long second slot)
                    continue;
                }
            }
        }

        private record ClassInfo(int nameIndex) {
        }

        private record DoubleInfo(double value) {
        }

        private record FieldRefInfo(int classIndex, int nameAndTypeIndex) {
        }

        private record FloatInfo(float value) {
        }

        private record IntegerInfo(int value) {
        }

        private record InterfaceMethodRefInfo(int classIndex, int nameAndTypeIndex) {
        }

        private record LongInfo(long value) {
        }

        private record MethodRefInfo(int classIndex, int nameAndTypeIndex) {
        }

        private record NameAndTypeInfo(int nameIndex, int descriptorIndex) {
        }

        private record StringInfo(int utf8Index) {
        }

        private record Utf8Info(String value) {
        }
    }

    /**
     * Represents an entry in the exception table of a method's Code attribute.
     *
     * @param startPc   start of the try block (inclusive)
     * @param endPc     end of the try block (exclusive)
     * @param handlerPc start of the exception handler
     * @param catchType constant pool index of the exception class, or 0 for any exception
     */
    public record ExceptionTableEntry(int startPc, int endPc, int handlerPc, int catchType) {
    }

    private record FieldInfo(int accessFlags, String name, String descriptor) {
    }

    /**
     * Represents a line number table entry for debugging.
     *
     * @param startPc    the bytecode offset where this line begins
     * @param lineNumber the source code line number
     */
    public record LineNumberEntry(int startPc, int lineNumber) {
    }

    /**
     * Represents a local variable table entry for debugging.
     *
     * @param startPc    the bytecode offset where the variable scope begins
     * @param length     the length of the variable scope
     * @param name       the variable name
     * @param descriptor the variable type descriptor
     * @param index      the local variable index
     */
    public record LocalVariableEntry(int startPc, int length, String name, String descriptor, int index) {
    }

    private record MethodInfo(
            int accessFlags,
            String name,
            String descriptor,
            MethodCode methodCode) {
    }

    /**
     * Represents a full frame of the stack map table.
     *
     * @param offsetDelta the distance to the previous frame
     * @param locals      the local variable types
     * @param stack       the operand stack types
     */
    record StackMapEntry(int offsetDelta, List<VerificationType> locals, List<VerificationType> stack) {
    }
}
