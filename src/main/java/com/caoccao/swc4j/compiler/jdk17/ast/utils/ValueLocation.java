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


package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.*;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;

/**
 * A place that has a value: a variable, a field, a property with accessors, an element of an array or a list, an
 * entry of a map, a character of a string or a length.
 * <p>
 * Reads, assignments, compound assignments, logical assignments, updates and destructuring use the same steps:
 * {@link #generateReceiver} and {@link #generateKey} push the prefix, which each of {@link #generateLoad} and
 * {@link #generateStore} consumes.
 */
public abstract class ValueLocation {
    private static final String ARRAY_LIST_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS;
    private static final String ERROR_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ErrorApiUtils";
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";
    /**
     * The expression or the pattern that names the value, for messages.
     */
    protected final ISwc4jAst ast;
    protected final ByteCodeCompiler compiler;
    private final GenericTypeInfo genericTypeInfo;
    private final String type;

    private ValueLocation(ByteCodeCompiler compiler, ISwc4jAst ast, String type, GenericTypeInfo genericTypeInfo) {
        this.compiler = compiler;
        this.ast = ast;
        this.type = type;
        this.genericTypeInfo = genericTypeInfo;
    }

    /**
     * Push the key of a record. A record with declared keys contains objects of this type only.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param keyExpr     the key
     * @param keyType     the declared type descriptor of the keys or null
     * @throws Swc4jByteCodeCompilerException if the key cannot be generated
     */
    public static void generateRecordKey(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr keyExpr, String keyType)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
        String targetType = ConstantJavaType.LJAVA_LANG_OBJECT;
        if (keyType != null) {
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)) {
                StringApiUtils.convertToString(code, classWriter, type);
                return;
            }
            String primitiveKeyType = TypeConversionUtils.getPrimitiveType(keyType);
            if (TypeConversionUtils.isNumericPrimitive(primitiveKeyType)
                    && TypeResolver.isAssignable(type, primitiveKeyType)) {
                targetType = TypeConversionUtils.getWrapperType(keyType);
            }
        }
        ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, type, targetType);
    }

    /**
     * Get the class that an expression refers to by its name or, in a static member, by this.
     *
     * @param compiler the compiler
     * @param expr     the expression
     * @return the internal name of the class or null if the expression has another value
     * @throws Swc4jByteCodeCompilerException if the name is an alias that cannot be resolved
     */
    public static String getClassReference(ByteCodeCompiler compiler, ISwc4jAstExpr expr)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstThisExpr) {
            return context.isStaticContext() ? context.getLexicalClassInternalName() : null;
        }
        String qualifiedName = AstUtils.extractQualifiedName(innerExpr);
        if (qualifiedName == null) {
            return null;
        }
        // A variable hides a class or a namespace with the same name
        int firstDot = qualifiedName.indexOf('.');
        String firstName = firstDot < 0 ? qualifiedName : qualifiedName.substring(0, firstDot);
        if (compiler.getTypeResolver().getVariableType(firstName) != null) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getTypeResolver().resolveClass(qualifiedName);
        return typeInfo == null ? null : typeInfo.getInternalName();
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private static String getMemberName(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr) {
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        return memberExpr.getProp() instanceof Swc4jAstPrivateName ? MemberResolver.getPrivateName(name) : name;
    }

    private static boolean isKeyed(ByteCodeCompiler compiler, String type) {
        return ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP);
    }

    /**
     * Find the location that an expression or an assignment target refers to.
     *
     * @param compiler the compiler
     * @param ast      the expression or the assignment target
     * @return the location or null if the compiler does not know one
     * @throws Swc4jByteCodeCompilerException if the member cannot be used
     */
    public static ValueLocation of(ByteCodeCompiler compiler, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return of(compiler, AstUtils.stripParentheses(parenExpr));
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return ofVariable(compiler, ast, bindingIdent.getId().getSym());
        }
        if (ast instanceof Swc4jAstIdent ident) {
            return ofVariable(compiler, ast, ident.getSym());
        }
        if (ast instanceof Swc4jAstMemberExpr memberExpr) {
            return ofMember(compiler, memberExpr);
        }
        return ast instanceof Swc4jAstSuperPropExpr superPropExpr ? ofSuperProperty(compiler, superPropExpr) : null;
    }

    /**
     * Get the location of a member of an object, whose type is known.
     *
     * @param compiler   the compiler
     * @param memberExpr the member expression
     * @param objType    the type of the object
     * @return the location, or null if the object has no such member
     * @throws Swc4jByteCodeCompilerException if the member cannot be accessed
     */
    public static ValueLocation of(
            ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr, GenericTypeInfo.ElementType objType)
            throws Swc4jByteCodeCompilerException {
        return objType.type() == null ? null : ofMember(
                compiler, memberExpr, objType.type(), objType.genericTypeInfo(), getMemberName(compiler, memberExpr),
                memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                        ? computedPropName.getExpr() : null,
                (code, classWriter) -> compiler.getExpressionProcessor().generateValue(
                        code, classWriter, memberExpr.getObj(), objType.type()));
    }

    private static ValueLocation ofMember(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr)
            throws Swc4jByteCodeCompilerException {
        String classInternalName = getClassReference(compiler, memberExpr.getObj());
        if (classInternalName == null) {
            return of(compiler, memberExpr, compiler.getTypeResolver().inferElementType(memberExpr.getObj()));
        }
        String name = getMemberName(compiler, memberExpr);
        return name == null ? null : ofStaticMember(compiler, memberExpr, classInternalName, name);
    }

    private static ValueLocation ofMember(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            String objType,
            GenericTypeInfo objTypeInfo,
            String name,
            ISwc4jAstExpr keyExpr,
            CodePart receiver) throws Swc4jByteCodeCompilerException {
        boolean isLength = ConstantJavaMethod.METHOD_LENGTH.equals(name);
        if (TypeConversionUtils.isArrayDescriptor(objType)) {
            if (isLength) {
                return new LengthLocation(compiler, ast, receiver, objType);
            }
            return keyExpr == null ? null
                    : new ArrayElementLocation(compiler, ast, receiver, objType, objTypeInfo, keyExpr);
        }
        if (!TypeConversionUtils.isObjectDescriptor(objType)) {
            return null;
        }
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
            return isLength ? new LengthLocation(compiler, ast, receiver, objType)
                    : keyExpr == null ? null : new CharacterLocation(compiler, ast, receiver, keyExpr);
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType)) {
            // The type is erased, so the kind of the object decides at runtime
            return name != null && name.startsWith("#") && keyExpr == null ? null
                    : new EntryLocation(compiler, ast, receiver, objType, null, keyExpr, name);
        }
        String owner = TypeConversionUtils.descriptorToInternalName(objType);
        if (name != null && (keyExpr == null || !isKeyed(compiler, objType))) {
            MemberResolver.ResolvedField field =
                    compiler.getMemberResolver().findAccessibleField(ast, owner, name, objType);
            if (field != null) {
                if (field.fieldInfo().isStatic()) {
                    throw getException(compiler, ast, "Field '" + name + "' of "
                            + field.owner().replace('/', '.') + " is static");
                }
                return new FieldLocation(compiler, ast, receiver, field);
            }
            MemberResolver.ResolvedProperty property =
                    compiler.getMemberResolver().findAccessibleProperty(ast, owner, name, objType);
            if (property != null) {
                return PropertyLocation.of(compiler, ast, receiver, property, name);
            }
            if (ErrorApiUtils.getPropertyType(name) != null
                    && ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_LANG_THROWABLE)) {
                return new ErrorPropertyLocation(compiler, ast, receiver, name);
            }
        }
        if (ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_LIST)) {
            if (isLength) {
                return new LengthLocation(compiler, ast, receiver, objType);
            }
            if (keyExpr == null) {
                return null;
            }
            // The name of a member that is calculated is a string or unknown
            return ArithmeticUtils.isErased(compiler, compiler.getTypeResolver().inferTypeFromExpr(keyExpr))
                    || ConstantJavaType.LJAVA_LANG_STRING.equals(compiler.getTypeResolver().inferTypeFromExpr(keyExpr))
                    ? new EntryLocation(compiler, ast, receiver, ConstantJavaType.LJAVA_LANG_OBJECT, null, keyExpr, name)
                    : new ListElementLocation(compiler, ast, receiver, objTypeInfo, keyExpr);
        }
        return ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_MAP)
                ? new EntryLocation(compiler, ast, receiver, objType, objTypeInfo, keyExpr, name) : null;
    }

    /**
     * Find the member of a value that is not an expression, but the source of a pattern.
     *
     * @param compiler the compiler
     * @param ast      the AST node for messages
     * @param objType  the type descriptor of the value
     * @param name     the name of the member
     * @param receiver pushes the value
     * @return the location or null if there is no such member
     * @throws Swc4jByteCodeCompilerException if the member cannot be used
     */
    public static ValueLocation ofProperty(
            ByteCodeCompiler compiler, ISwc4jAst ast, String objType, String name, CodePart receiver)
            throws Swc4jByteCodeCompilerException {
        return ofMember(compiler, ast, objType, null, name, null, receiver);
    }

    private static ValueLocation ofStaticMember(
            ByteCodeCompiler compiler, ISwc4jAst ast, String owner, String name) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedField field = compiler.getMemberResolver().findAccessibleField(ast, owner, name, null);
        if (field != null) {
            if (!field.fieldInfo().isStatic()) {
                throw getException(compiler, ast, "Field '" + name + "' of "
                        + field.owner().replace('/', '.') + " is not static");
            }
            return new StaticFieldLocation(compiler, ast, field, name);
        }
        MemberResolver.ResolvedProperty property =
                compiler.getMemberResolver().findAccessibleProperty(ast, owner, name, null);
        return property == null ? null : PropertyLocation.of(compiler, ast, null, property, name);
    }

    private static ValueLocation ofSuperProperty(ByteCodeCompiler compiler, Swc4jAstSuperPropExpr superPropExpr)
            throws Swc4jByteCodeCompilerException {
        String fieldName = AstUtils.extractSuperPropertyName(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), superPropExpr);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String currentClass = context.getLexicalClassInternalName();
        if (currentClass == null) {
            throw getException(compiler, superPropExpr, "super property access outside of class context");
        }
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, currentClass);
        CodePart receiver = (code, classWriter) -> ThisUtils.loadThis(compiler, code, classWriter, superPropExpr);
        MemberResolver.ResolvedField field = superClass == null ? null
                : compiler.getMemberResolver().findAccessibleField(superPropExpr, superClass, fieldName, null);
        if (field == null) {
            MemberResolver.ResolvedProperty property = superClass == null ? null
                    : compiler.getMemberResolver().findAccessibleProperty(superPropExpr, superClass, fieldName, null);
            if (property == null) {
                throw getException(compiler, superPropExpr, "Field not found in super hierarchy: " + fieldName);
            }
            return PropertyLocation.of(compiler, superPropExpr, receiver, property, fieldName);
        }
        if (field.fieldInfo().isStatic()) {
            return new StaticFieldLocation(compiler, superPropExpr, field, fieldName);
        }
        if (context.isStaticContext()) {
            throw getException(compiler, superPropExpr, "Field '" + fieldName + "' is not static");
        }
        return new FieldLocation(compiler, superPropExpr, receiver, field);
    }

    private static ValueLocation ofVariable(ByteCodeCompiler compiler, ISwc4jAst ast, String name)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getMemory().getCompilationContext().getInferredType(name, null);
        if (type != null) {
            return new VariableLocation(compiler, ast, name, type);
        }
        MemberResolver.ResolvedField field = compiler.getTypeResolver().findModuleVariable(name);
        return field == null ? null : new StaticFieldLocation(compiler, ast, field, name);
    }

    /**
     * Report an error if the location cannot get a value.
     *
     * @throws Swc4jByteCodeCompilerException if an assignment is not allowed
     */
    public void checkAssignable() throws Swc4jByteCodeCompilerException {
    }

    /**
     * Duplicate the value on top of the stack and insert it below the prefix, so that it remains after
     * {@link #generateStore(CodeBuilder, ClassWriter)}.
     *
     * @param code      the code
     * @param valueType the type descriptor of the value
     */
    public void generateDuplicate(CodeBuilder code, String valueType) {
        boolean isCategory2 = CodeGeneratorUtils.getSlotSize(valueType) == 2;
        switch (getPrefixSize()) {
            case 0 -> {
                if (isCategory2) {
                    code.dup2();
                } else {
                    code.dup();
                }
            }
            case 1 -> {
                if (isCategory2) {
                    code.dup2_x1();
                } else {
                    code.dup_x1();
                }
            }
            default -> {
                if (isCategory2) {
                    code.dup2_x2();
                } else {
                    code.dup_x2();
                }
            }
        }
    }

    /**
     * Duplicate the prefix, because it is needed for the load and for the store.
     *
     * @param code the code
     */
    public void generateDuplicatePrefix(CodeBuilder code) {
        switch (getPrefixSize()) {
            case 0 -> {
            }
            case 1 -> code.dup();
            default -> code.dup2();
        }
    }

    /**
     * Push the index or the key.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the key cannot be generated
     */
    public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
    }

    /**
     * Replace the prefix by the value.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the value cannot be loaded
     */
    public abstract void generateLoad(CodeBuilder code, ClassWriter classWriter)
            throws Swc4jByteCodeCompilerException;

    /**
     * Push the object that has the value.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the object cannot be generated
     */
    public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
    }

    /**
     * Store the value on top of the stack and remove the prefix below it.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the value cannot be stored
     */
    public abstract void generateStore(CodeBuilder code, ClassWriter classWriter)
            throws Swc4jByteCodeCompilerException;

    /**
     * Push the value.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the value cannot be loaded
     */
    public void generateValue(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
        generateReceiver(code, classWriter);
        generateKey(code, classWriter);
        generateLoad(code, classWriter);
    }

    /**
     * Get the declared content of the value if it is a collection.
     *
     * @return the type info or null
     */
    public GenericTypeInfo getGenericTypeInfo() {
        return genericTypeInfo;
    }

    /**
     * Get the number of values that a load and a store consume besides the value itself.
     *
     * @return 0, 1 or 2, all of them take one slot
     */
    public int getPrefixSize() {
        return 0;
    }

    /**
     * Get the type of the value.
     *
     * @return the type descriptor, which is Object for the elements of lists and maps without declared types
     */
    public String getType() {
        return type;
    }

    /**
     * Check if the location can contain values of any type.
     *
     * @return true for the elements of lists and maps without declared types
     */
    public boolean isErased() {
        return false;
    }

    private static final class ArrayElementLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;

        private ArrayElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String arrayType,
                GenericTypeInfo arrayTypeInfo,
                ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver, TypeConversionUtils.getArrayElementType(arrayType),
                    arrayTypeInfo == null ? null : arrayTypeInfo.getElementType().genericTypeInfo());
            this.keyExpr = keyExpr;
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            CodeGeneratorUtils.loadArrayElement(code, getType());
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            CodeGeneratorUtils.storeArrayElement(code, getType());
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }
    }

    /**
     * A character of a string, which can only be read.
     */
    private static final class CharacterLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;

        private CharacterLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver, ConstantJavaType.LJAVA_LANG_STRING, null);
            this.keyExpr = keyExpr;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            throw getException(compiler, ast, "Cannot assign to a character of a string, because strings are immutable");
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_STRING_API_UTILS,
                    "characterAtOrNull", "(Ljava/lang/String;I)Ljava/lang/String;"));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            checkAssignable();
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }
    }

    /**
     * An entry of a map, or a member of an object whose type is erased.
     */
    private static final class EntryLocation extends ReceiverLocation {
        private final GenericTypeInfo.ElementType elementType;
        private final boolean isMap;
        private final ISwc4jAstExpr keyExpr;
        private final String keyType;
        private final String name;

        private EntryLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String objType,
                GenericTypeInfo objTypeInfo,
                ISwc4jAstExpr keyExpr,
                String name) {
            super(compiler, ast, receiver,
                    objTypeInfo == null || !objTypeInfo.isRecord() ? ConstantJavaType.LJAVA_LANG_OBJECT
                            : objTypeInfo.getElementType().getBoxedType(),
                    objTypeInfo == null || !objTypeInfo.isRecord() ? null
                            : objTypeInfo.getElementType().genericTypeInfo());
            elementType = objTypeInfo == null || !objTypeInfo.isRecord() ? null : objTypeInfo.getElementType();
            keyType = objTypeInfo == null ? null : objTypeInfo.keyType();
            isMap = !ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType);
            this.keyExpr = keyExpr;
            this.name = name;
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (keyExpr == null) {
                code.ldc(classWriter.getConstantPool().addString(name));
            } else {
                generateRecordKey(compiler, code, classWriter, keyExpr, keyType);
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            var cp = classWriter.getConstantPool();
            if (isMap) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, ConstantJavaMethod.METHOD_GET,
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
                ValueConversionUtils.convertElement(compiler, code, classWriter, ast, getType());
            } else {
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
            }
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            var cp = classWriter.getConstantPool();
            if (isMap) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, "put",
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 3);
                code.pop();
            } else {
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "setMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V"));
            }
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }

        @Override
        public boolean isErased() {
            return elementType == null;
        }
    }

    /**
     * A property that JavaScript errors have, and which a Java exception has as a method.
     */
    private static final class ErrorPropertyLocation extends ReceiverLocation {
        private final String name;

        private ErrorPropertyLocation(ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, String name) {
            super(compiler, ast, receiver, ErrorApiUtils.getPropertyType(name), null);
            this.name = name;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            throw getException(compiler, ast, "Cannot assign to the property " + name + " of an exception");
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(ERROR_API_UTILS,
                    ErrorApiUtils.getMethodName(name), "(Ljava/lang/Throwable;)" + getType()));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            checkAssignable();
        }
    }

    private static final class FieldLocation extends ReceiverLocation {
        private final MemberResolver.ResolvedField field;

        private FieldLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, MemberResolver.ResolvedField field) {
            super(compiler, ast, receiver, field.fieldInfo().descriptor(), field.fieldInfo().genericTypeInfo());
            this.field = field;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            CompilationContext context = compiler.getMemory().getCompilationContext();
            boolean isInitialized = context.isConstructor() && !context.isStaticContext()
                    && field.owner().equals(context.getLexicalClassInternalName())
                    && ast instanceof Swc4jAstMemberExpr memberExpr
                    && AstUtils.stripParentheses(memberExpr.getObj()) instanceof Swc4jAstThisExpr;
            if (field.fieldInfo().isReadonly() && !isInitialized) {
                throw getException(compiler, ast, "Cannot assign to '" + field.fieldInfo().name()
                        + "' because it is a read-only field");
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, field, false);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, field, true);
        }
    }

    private static final class LengthLocation extends ReceiverLocation {
        private final String objType;

        private LengthLocation(ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, String objType) {
            super(compiler, ast, receiver, ConstantJavaType.ABBR_INTEGER, null);
            this.objType = objType;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                throw getException(compiler, ast, "Cannot set length on Java array - array size is fixed");
            }
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
                throw getException(compiler, ast, "Cannot set the length of a string");
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            var cp = classWriter.getConstantPool();
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                code.arraylength();
            } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                        ConstantJavaMethod.METHOD_LENGTH, ConstantJavaDescriptor.__I));
            } else {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_LIST,
                        ConstantJavaMethod.METHOD_SIZE, ConstantJavaDescriptor.__I), 1);
            }
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, "setLength", "(Ljava/util/List;I)V"));
        }
    }

    private static final class ListElementLocation extends ReceiverLocation {
        private final GenericTypeInfo.ElementType elementType;
        private final ISwc4jAstExpr keyExpr;

        private ListElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                GenericTypeInfo.ElementType elementType,
                ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver,
                    elementType == null ? ConstantJavaType.LJAVA_LANG_OBJECT : elementType.getBoxedType(),
                    elementType == null ? null : elementType.genericTypeInfo());
            this.elementType = elementType;
            this.keyExpr = keyExpr;
        }

        private ListElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                GenericTypeInfo listTypeInfo,
                ISwc4jAstExpr keyExpr) {
            this(compiler, ast, receiver, getElementType(listTypeInfo, keyExpr), keyExpr);
        }

        private static GenericTypeInfo.ElementType getElementType(
                GenericTypeInfo listTypeInfo, ISwc4jAstExpr keyExpr) {
            if (listTypeInfo == null || listTypeInfo.isRecord()) {
                return null;
            }
            BigDecimal index = listTypeInfo.isTuple() ? ConstantUtils.getNumber(keyExpr) : null;
            Integer position = index == null ? null : ConstantUtils.toInt(index);
            return position == null || position < 0
                    ? listTypeInfo.getElementType() : listTypeInfo.getElementType(position);
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, ConstantJavaMethod.METHOD_GET, "(Ljava/util/List;I)Ljava/lang/Object;"));
            ValueConversionUtils.convertElement(compiler, code, classWriter, ast, getType());
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, ConstantJavaMethod.METHOD_SET, "(Ljava/util/List;ILjava/lang/Object;)V"));
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }

        @Override
        public boolean isErased() {
            return elementType == null;
        }
    }

    /**
     * A property that methods read and write.
     */
    private static final class PropertyLocation extends ReceiverLocation {
        private final MethodInfo getter;
        private final boolean isStatic;
        private final String name;
        private final MemberResolver.ResolvedProperty property;
        private final MethodInfo setter;

        private PropertyLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedProperty property,
                String name,
                String type,
                boolean isStatic) {
            super(compiler, ast, receiver, type, property.propertyInfo().getter() == null ? null
                    : property.propertyInfo().getter().signature().returnTypeInfo());
            this.property = property;
            this.name = name;
            this.isStatic = isStatic;
            getter = property.propertyInfo().getter();
            setter = property.propertyInfo().setter();
        }

        private static PropertyLocation of(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedProperty property,
                String name) throws Swc4jByteCodeCompilerException {
            MethodInfo getter = property.propertyInfo().getter();
            MethodInfo setter = property.propertyInfo().setter();
            boolean isStatic = (getter == null ? setter : getter).isStatic();
            if (isStatic != (receiver == null) && !(ast instanceof Swc4jAstSuperPropExpr)) {
                throw getException(compiler, ast, "Property '" + name + "' of "
                        + property.owner().replace('/', '.') + (isStatic ? " is static" : " is not static"));
            }
            return new PropertyLocation(compiler, ast, receiver, property, name, getter == null
                    ? ScoreUtils.parseParameterDescriptors(setter.descriptor()).get(0) : getter.returnType(), isStatic);
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (setter == null) {
                throw getException(compiler, ast, "Cannot assign to '" + name + "' because it is a read-only property");
            }
        }

        private void generateCall(CodeBuilder code, ClassWriter classWriter, MethodInfo methodInfo)
                throws Swc4jByteCodeCompilerException {
            MemberResolver.ResolvedMethod method =
                    new MemberResolver.ResolvedMethod(property.owner(), methodInfo, property.isInterface());
            if (ast instanceof Swc4jAstSuperPropExpr) {
                MemberAccessorUtils.generateSuperCall(compiler, code, classWriter, ast, method);
            } else {
                CallUtils.generateInvocation(compiler, code, classWriter, ast, method);
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (getter == null) {
                throw getException(compiler, ast, "Property '" + name + "' has no getter");
            }
            generateCall(code, classWriter, getter);
        }

        @Override
        public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (!isStatic) {
                super.generateReceiver(code, classWriter);
            }
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            checkAssignable();
            // The type of a setter can be different from the type of the getter
            ValueConversionUtils.convert(compiler, code, classWriter, ast, getType(),
                    ScoreUtils.parseParameterDescriptors(setter.descriptor()).get(0));
            generateCall(code, classWriter, setter);
        }

        @Override
        public int getPrefixSize() {
            return isStatic ? 0 : 1;
        }
    }

    private abstract static class ReceiverLocation extends ValueLocation {
        private final CodePart receiver;

        private ReceiverLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String type,
                GenericTypeInfo genericTypeInfo) {
            super(compiler, ast, type, genericTypeInfo);
            this.receiver = receiver;
        }

        /**
         * Push the index of an element. A number that is no index becomes -1, which no collection has.
         */
        protected static void generateIndex(
                ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr keyExpr)
                throws Swc4jByteCodeCompilerException {
            var cp = classWriter.getConstantPool();
            String keyType = compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
            String primitiveType = TypeConversionUtils.getPrimitiveType(keyType);
            switch (primitiveType) {
                case ConstantJavaType.ABBR_LONG -> {
                    ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, keyType, primitiveType);
                    code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_MATH, "toIntExact", "(J)I"));
                }
                case ConstantJavaType.ABBR_FLOAT, ConstantJavaType.ABBR_DOUBLE -> {
                    ValueConversionUtils.convert(
                            compiler, code, classWriter, keyExpr, keyType, ConstantJavaType.ABBR_DOUBLE);
                    code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "toIndex", "(D)I"));
                }
                case ConstantJavaType.LJAVA_LANG_STRING -> code.invokestatic(cp.addMethodRef(
                        ConstantJavaType.JAVA_LANG_INTEGER, ConstantJavaMethod.METHOD_PARSE_INT,
                        ConstantJavaDescriptor.LJAVA_LANG_STRING__I));
                default -> ValueConversionUtils.convert(
                        compiler, code, classWriter, keyExpr, keyType, ConstantJavaType.ABBR_INTEGER);
            }
        }

        @Override
        public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            receiver.generate(code, classWriter);
        }

        @Override
        public int getPrefixSize() {
            return 1;
        }
    }

    private static final class StaticFieldLocation extends ValueLocation {
        private final MemberResolver.ResolvedField field;
        private final String name;

        private StaticFieldLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, MemberResolver.ResolvedField field, String name) {
            super(compiler, ast, field.fieldInfo().descriptor(), field.fieldInfo().genericTypeInfo());
            this.field = field;
            this.name = name;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            JavaTypeInfo typeInfo =
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(field.owner());
            if (typeInfo != null && typeInfo.isEnum()) {
                throw getException(compiler, ast,
                        "Cannot assign to a member of enum " + field.owner().replace('/', '.'));
            }
            CompilationContext context = compiler.getMemory().getCompilationContext();
            if (field.fieldInfo().isReadonly() && !(context.isConstructor() && context.isStaticContext()
                    && field.owner().equals(context.getLexicalClassInternalName()))) {
                throw getException(compiler, ast, "Cannot assign to '" + name + "' because it is not mutable");
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, field, false);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, field, true);
        }
    }

    private static final class VariableLocation extends ValueLocation {
        private final String name;

        private VariableLocation(ByteCodeCompiler compiler, ISwc4jAst ast, String name, String type) {
            super(compiler, ast, type,
                    compiler.getMemory().getCompilationContext().getVariableDetails(name).genericTypeInfo());
            this.name = name;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            CompilationContext context = compiler.getMemory().getCompilationContext();
            VariableUtils.checkAssignable(compiler, ast, name,
                    context.getLocalVariableTable().getVariable(name), context.getCapturedVariable(name));
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            VariableUtils.loadVariable(compiler, code, classWriter, name);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            VariableUtils.storeInHolder(compiler, code, classWriter, ast, name, getType());
        }
    }

    /**
     * Generates a part of the code.
     */
    @FunctionalInterface
    public interface CodePart {
        /**
         * Generate the code.
         *
         * @param code        the code
         * @param classWriter the class writer
         * @throws Swc4jByteCodeCompilerException if the code cannot be generated
         */
        void generate(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException;
    }
}
