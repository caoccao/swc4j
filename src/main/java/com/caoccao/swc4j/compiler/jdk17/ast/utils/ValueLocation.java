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
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstNumber;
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
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.TypeNarrowing;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.memory.ScopedStandaloneFunctionRegistry;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.math.BigDecimal;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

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
    private static final String OBJECT_OBJECT__OBJECT = "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;";
    /**
     * The expression or the pattern that names the value, for messages.
     */
    protected final ISwc4jAst ast;
    protected final ByteCodeCompiler compiler;
    private final GenericTypeInfo.ElementType elementType;

    private ValueLocation(ByteCodeCompiler compiler, ISwc4jAst ast, GenericTypeInfo.ElementType elementType) {
        this.compiler = compiler;
        this.ast = ast;
        this.elementType = elementType;
    }

    /** Reject arithmetic updates whose result can leave the declared set of literal values. */
    public void checkUpdate() throws Swc4jByteCodeCompilerException {
        var info = getGenericTypeInfo();
        if (info != null && !info.isConstant() && info.getLiterals() != null) {
            throw getException(compiler, ast, "An update can leave the declared literal type");
        }
    }

    /**
     * Check that the declaration of an object allows to change its members.
     *
     * @param compiler   the compiler
     * @param memberExpr the member that changes
     * @throws Swc4jByteCodeCompilerException if the object is the value of {@code as const}
     */
    public static void checkWritable(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo typeInfo = compiler.getTypeResolver().inferGenericTypeInfo(memberExpr.getObj());
        if (typeInfo != null && typeInfo.isTuple() && memberExpr.getProp() instanceof Swc4jAstComputedPropName key
                && LiteralUtils.getConstant(compiler, key.getExpr()) instanceof BigDecimal index
                && (index.signum() < 0 || ConstantUtils.toInt(index) == null
                || !typeInfo.hasRest() && index.compareTo(BigDecimal.valueOf(typeInfo.getElementTypes().size())) >= 0)) {
            throw getException(compiler, memberExpr, "Tuple index out of bounds");
        }
        if (typeInfo != null && typeInfo.isReadonly()) {
            throw getException(compiler, memberExpr, "Cannot change " + AstUtils.getSourceText(compiler, memberExpr)
                    + ", because its object is read-only");
        }
    }

    /**
     * Push the key of an entry.
     * <p>
     * The keys of a record have its key type, and the keys of other objects are strings, as in JavaScript. A Java map
     * without a key type gets the key unchanged.
     *
     * @param compiler    the compiler
     * @param code        the code builder
     * @param classWriter the class writer
     * @param keyExpr     the key
     * @param keyType     the type of the keys or null if it is not known
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateRecordKey(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr keyExpr, String keyType)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)) {
            StringApiUtils.convertToString(code, classWriter, type);
            return;
        }
        String primitiveKeyType = keyType == null ? null : TypeConversionUtils.getPrimitiveType(keyType);
        if (!TypeConversionUtils.isNumericPrimitive(primitiveKeyType)) {
            ValueConversionUtils.convert(
                    compiler, code, classWriter, keyExpr, type, ConstantJavaType.LJAVA_LANG_OBJECT);
            return;
        }
        String wrapperKeyType = TypeConversionUtils.getWrapperType(keyType);
        boolean isZeroPossible = ArithmeticUtils.isFloatingPoint(type) && ConstantUtils.getNumber(keyExpr) == null;
        if (isZeroPossible && TypeConversionUtils.isPrimitiveType(type)) {
            // Both zeros are the same key, and the sum of them is the positive one
            ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, type, ConstantJavaType.ABBR_DOUBLE);
            code.dconst(0);
            code.dadd();
            ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, ConstantJavaType.ABBR_DOUBLE, type);
            isZeroPossible = false;
        }
        if (!isZeroPossible && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type))
                && TypeResolver.isAssignable(type, primitiveKeyType)) {
            ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, type, wrapperKeyType);
            return;
        }
        // The key can be the text of a number, for example in a for-in loop
        var cp = classWriter.getConstantPool();
        ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, type, ConstantJavaType.LJAVA_LANG_OBJECT);
        code.ldc(cp.addClass(TypeConversionUtils.descriptorToInternalName(wrapperKeyType)));
        code.invokestatic(cp.addMethodRef(
                OBJECT_API_UTILS, "toKey", "(Ljava/lang/Object;Ljava/lang/Class;)Ljava/lang/Object;"));
    }

    /**
     * Get the class that an expression names, so that its static members are accessed. A variable hides a class with the
     * same name. The members of a namespace are static members, too.
     *
     * @param compiler the compiler
     * @param expr     the expression
     * @return the internal name of the class or null if the expression has a value
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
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
        int firstDot = qualifiedName.indexOf('.');
        String firstName = firstDot < 0 ? qualifiedName : qualifiedName.substring(0, firstDot);
        if (compiler.getTypeResolver().getVariableType(firstName) != null) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getTypeResolver().resolveClass(qualifiedName);
        String namespace = typeInfo == null || !typeInfo.isDeclaredInTypeScript() ? getNamespaceClass(compiler, qualifiedName) : null;
        return namespace != null || typeInfo == null ? namespace : typeInfo.getInternalName();
    }

    /**
     * Get the name of a member that is known at compile time, also as a string or a constant in brackets.
     *
     * @param compiler   the compiler
     * @param memberExpr the member expression
     * @return the name or null if the key is something else
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    static String getConstantName(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr)
            throws Swc4jByteCodeCompilerException {
        return !(memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName)
                ? getMemberName(compiler, memberExpr)
                : AstUtils.getConstantName(compiler, computedPropName.getExpr());
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private static String getMemberName(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr) {
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        return memberExpr.getProp() instanceof Swc4jAstPrivateName ? MemberResolver.getPrivateName(name) : name;
    }

    private static String getNamespaceClass(ByteCodeCompiler compiler, String name) {
        ScopedStandaloneFunctionRegistry registry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        String packageName = compiler.getMemory().getScopedPackage().getCurrentPackage();
        while (true) {
            String namespace = packageName.isEmpty() ? name : packageName + "." + name;
            String className = registry.getDummyClassName(namespace);
            if (className != null) {
                return namespace.replace('.', '/') + "/" + className;
            }
            if (packageName.isEmpty()) {
                return null;
            }
            packageName = packageName.substring(0, Math.max(0, packageName.lastIndexOf('.')));
        }
    }

    /**
     * Get the identity of a variable or a member, which type guards refer to.
     *
     * @param compiler the compiler
     * @param ast      the expression
     * @return the variable followed by the names of the members, or null if the expression is something else
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static List<Object> getReference(ByteCodeCompiler compiler, ISwc4jAst ast)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return getReference(compiler, parenExpr.getExpr());
        }
        if (ast instanceof Swc4jAstTsNonNullExpr tsNonNullExpr) {
            return getReference(compiler, tsNonNullExpr.getExpr());
        }
        if (ast instanceof Swc4jAstThisExpr) {
            return List.of("this");
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return getReference(compiler, bindingIdent.getId());
        }
        if (ast instanceof Swc4jAstIdent ident) {
            Object variable = context.getLocalVariableTable().getVariable(ident.getSym());
            if (variable == null) {
                variable = context.getCapturedVariable(ident.getSym());
            }
            if (variable == null) {
                MemberResolver.ResolvedField field = compiler.getTypeResolver().findModuleVariable(ident.getSym());
                variable = field == null ? null : field.owner() + "." + ident.getSym();
            }
            return variable == null ? null : List.of(variable);
        }
        String memberName = ast instanceof Swc4jAstMemberExpr memberExpr ? getConstantName(compiler, memberExpr) : null;
        if (ast instanceof Swc4jAstMemberExpr memberExpr && memberName != null) {
            List<Object> receiver = getReference(compiler, memberExpr.getObj());
            if (receiver == null) {
                String className = getClassReference(compiler, memberExpr.getObj());
                receiver = className == null ? null : List.of("class " + className);
            }
            if (receiver != null) {
                List<Object> reference = new ArrayList<>(receiver);
                reference.add(memberName);
                return reference;
            }
        }
        return null;
    }

    private static boolean isKeyed(ByteCodeCompiler compiler, String type) {
        return ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP);
    }

    private static ValueLocation narrow(ByteCodeCompiler compiler, ISwc4jAst ast, ValueLocation location)
            throws Swc4jByteCodeCompilerException {
        TypeNarrowing typeNarrowing = compiler.getMemory().getCompilationContext().getTypeNarrowing();
        List<Object> reference = location == null || typeNarrowing.isEmpty() ? null : getReference(compiler, ast);
        GenericTypeInfo.ElementType type = reference == null ? null : typeNarrowing.getType(reference);
        return type == null || type.equals(location.elementType) ? location : new NarrowedLocation(location, type);
    }

    /**
     * Get the location that an expression or a pattern names.
     *
     * @param compiler the compiler
     * @param ast      the expression or the pattern
     * @return the location or null if the expression has no location
     * @throws Swc4jByteCodeCompilerException if the member exists, but cannot be accessed
     */
    public static ValueLocation of(ByteCodeCompiler compiler, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return of(compiler, AstUtils.stripParentheses(parenExpr));
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return narrow(compiler, ast, ofVariable(compiler, ast, bindingIdent.getId().getSym()));
        }
        if (ast instanceof Swc4jAstIdent ident) {
            return narrow(compiler, ast, ofVariable(compiler, ast, ident.getSym()));
        }
        if (ast instanceof Swc4jAstMemberExpr memberExpr) {
            return ofMember(compiler, memberExpr);
        }
        return ast instanceof Swc4jAstSuperPropExpr superPropExpr ? ofSuperProperty(compiler, superPropExpr) : null;
    }

    /**
     * Get the location of a member of a value whose type is known already.
     *
     * @param compiler   the compiler
     * @param memberExpr the member expression
     * @param objType    the type of the value
     * @return the location or null if the member does not exist
     * @throws Swc4jByteCodeCompilerException if the member exists, but cannot be accessed
     */
    public static ValueLocation of(
            ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr, GenericTypeInfo.ElementType objType)
            throws Swc4jByteCodeCompilerException {
        return of(compiler, memberExpr, objType, (code, writer) ->
                compiler.getExpressionProcessor().generateValue(code, writer, memberExpr.getObj(), objType.type()));
    }

    /** Resolve a member with a caller-provided receiver, for instance the non-null branch of an optional chain. */
    public static ValueLocation of(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr,
                                   GenericTypeInfo.ElementType objType, CodePart receiver)
            throws Swc4jByteCodeCompilerException {
        if (objType.type() == null) {
            return null;
        }
        var visible = ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType.type())
                || memberExpr.getProp() instanceof Swc4jAstComputedPropName && getMemberName(compiler, memberExpr) == null
                ? compiler.getTypeResolver().toVisibleType(objType) : objType;
        for (GenericTypeInfo.ElementType type : visible.isKind(GenericTypeInfo.Kind.INTERSECTION)
                ? visible.genericTypeInfo().getElementTypes() : List.of(visible)) {
            if (visible.isKind(GenericTypeInfo.Kind.INTERSECTION) && type.isKind(GenericTypeInfo.Kind.RECORD)) {
                // A generated instance stores its index entries separately from the declared fields.
                return narrow(compiler, memberExpr, new EntryLocation(compiler, memberExpr,
                        receiver,
                        GenericTypeInfo.ElementType.OBJECT.withTypeInfo(type.genericTypeInfo()),
                        memberExpr.getProp() instanceof Swc4jAstComputedPropName key ? key.getExpr() : null,
                        getMemberName(compiler, memberExpr)));
            }
            ValueLocation location = ofMember(
                    compiler, memberExpr, type, getMemberName(compiler, memberExpr),
                    memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                            ? computedPropName.getExpr() : null,
                    (code, classWriter) -> {
                        receiver.generate(code, classWriter);
                        // The members of the other types of an intersection need a cast
                        ValueConversionUtils.generateCast(
                                compiler, code, classWriter, memberExpr, objType.type(), type.type());
                    });
            if (location != null) {
                return narrow(compiler, memberExpr, location);
            }
        }
        return null;
    }

    private static ValueLocation ofMember(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr)
            throws Swc4jByteCodeCompilerException {
        String classInternalName = getClassReference(compiler, memberExpr.getObj());
        if (classInternalName == null) {
            return of(compiler, memberExpr, compiler.getTypeResolver().inferElementType(memberExpr.getObj()));
        }
        String name = getMemberName(compiler, memberExpr);
        return name == null ? null
                : narrow(compiler, memberExpr, ofStaticMember(compiler, memberExpr, classInternalName, name));
    }

    static ValueLocation ofMember(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            GenericTypeInfo.ElementType objElementType,
            String name,
            ISwc4jAstExpr keyExpr,
            CodePart receiver) throws Swc4jByteCodeCompilerException {
        if (name == null && keyExpr != null) {
            name = AstUtils.getConstantName(compiler, keyExpr);
        }
        String objType = objElementType.type();
        GenericTypeInfo objTypeInfo = objElementType.genericTypeInfo();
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
            if (isLength || keyExpr == null) {
                return isLength ? new LengthLocation(compiler, ast, receiver, objType) : null;
            }
            String keyType = compiler.getTypeResolver().inferTypeFromExpr(keyExpr);
            return ArithmeticUtils.isErased(compiler, keyType) || ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)
                    ? new EntryLocation(compiler, ast, receiver, GenericTypeInfo.ElementType.OBJECT, keyExpr, name)
                    : new CharacterLocation(compiler, ast, receiver, keyExpr);
        }
        if (ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType)) {
            // A private name is never the key of an entry
            return name != null && name.startsWith("#") && keyExpr == null ? null
                    : new EntryLocation(compiler, ast, receiver, objElementType, keyExpr, name);
        }
        String owner = TypeConversionUtils.descriptorToInternalName(objType);
        MemberResolver memberResolver = compiler.getMemberResolver();
        if (name != null && (keyExpr == null || !isKeyed(compiler, objType)
                || (isLength || "raw".equals(name))
                && ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY.equals(objType))) {
            MemberResolver.ResolvedField field = memberResolver.findAccessibleField(ast, owner, name, objType);
            if (field != null) {
                if (field.fieldInfo().isStatic()) {
                    throw getException(compiler, ast, "Field '" + name + "' of "
                            + field.owner().replace('/', '.') + " is static");
                }
                return new FieldLocation(compiler, ast, receiver, field,
                        memberResolver.getTypeArguments(objElementType, field.owner()));
            }
            MemberResolver.ResolvedProperty property = memberResolver.findProperty(owner, name);
            if (property != null) {
                if (property.propertyInfo().getter() == null) {
                    memberResolver.checkPendingMember(owner, name);
                }
                return PropertyLocation.of(compiler, ast, receiver, property, name, objElementType);
            }
            if (ErrorApiUtils.getPropertyType(name) != null
                    && ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_LANG_THROWABLE)) {
                return new ErrorPropertyLocation(compiler, ast, receiver, name);
            }
        }
        if (name != null) {
            memberResolver.checkPendingMember(owner, name);
        }
        if (keyExpr != null && ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY
                .equals(objType)) {
            MethodInfo getter = new MethodInfo(ConstantJavaMethod.METHOD_GET, "(I)Ljava/lang/String;",
                    ConstantJavaType.LJAVA_LANG_STRING, false, false);
            return new IndexedPropertyLocation(compiler, ast, receiver, new MemberResolver.ResolvedProperty(
                    owner, new PropertyInfo(getter, null), false), objElementType, keyExpr, name);
        }
        if (ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_LIST)) {
            if (isLength) {
                return new LengthLocation(compiler, ast, receiver, objType);
            }
            if (keyExpr == null) {
                return null;
            }
            String keyType = compiler.getTypeResolver().inferTypeFromExpr(keyExpr);
            // A string can be the name of a property such as length
            return ArithmeticUtils.isErased(compiler, keyType) || ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)
                    ? new EntryLocation(compiler, ast, receiver, GenericTypeInfo.ElementType.OBJECT, keyExpr, name)
                    : new ListElementLocation(
                    compiler, ast, receiver, memberResolver.getCollectionTypeInfo(objElementType), keyExpr);
        }
        if (ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_MAP)) {
            return new EntryLocation(compiler, ast, receiver,
                    objElementType.withTypeInfo(memberResolver.getCollectionTypeInfo(objElementType)), keyExpr, name);
        }
        if (name != null) {
            OptionalMethodLocation location =
                    OptionalMethodLocation.of(compiler, ast, receiver, owner, name, objElementType);
            if (location != null) {
                return location;
            }
        }
        if (ConstantJavaType.LJAVA_LANG_STRING.equals(ValueConversionUtils.getEnumValueType(compiler, objType))) {
            // A member of an enum is used like its value
            if (isLength) {
                return new LengthLocation(compiler, ast, receiver, objType);
            }
            if (keyExpr != null) {
                return new CharacterLocation(compiler, ast, (code, classWriter) -> {
                    receiver.generate(code, classWriter);
                    ValueConversionUtils.convert(
                            compiler, code, classWriter, ast, objType, ConstantJavaType.LJAVA_LANG_STRING);
                }, keyExpr);
            }
        }
        GenericTypeInfo indexTypeInfo =
                name != null && name.startsWith("#") ? null : memberResolver.findIndexTypeInfo(owner);
        if (indexTypeInfo != null) {
            // The runtime helper looks for a declared member first
            return new EntryLocation(compiler, ast, receiver,
                    new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_OBJECT, indexTypeInfo), keyExpr, name);
        }
        MemberResolver.ResolvedProperty indexProperty =
                name != null && name.startsWith("#") ? null : memberResolver.findProperty(owner, JavaTypeInfo.INDEX_PROPERTY);
        if (indexProperty == null && keyExpr != null) {
            GenericTypeInfo keys = compiler.getTypeResolver().inferGenericTypeInfo(keyExpr);
            if (keys != null && keys.getLiterals() != null) {
                for (Object key : keys.getLiterals()) {
                    String candidate = String.valueOf(key);
                    memberResolver.findAccessibleField(ast, owner, candidate, objType);
                    // A key union can include the method currently being inferred. Its result cannot
                    // refine a read of several different members until all of them have a type.
                    if (keys.getLiterals().size() == 1) {
                        memberResolver.checkPendingMember(owner, candidate);
                    }
                }
            }
            var members = compiler.getTypeResolver().getMemberTypes(objElementType, true);
            if (name == null ? !members.isEmpty() : members.containsKey(name)) {
                return new EntryLocation(compiler, ast, receiver, GenericTypeInfo.ElementType.OBJECT.withTypeInfo(
                        GenericTypeInfo.ofObject(members, () -> members)), keyExpr, name);
            }
        }
        return indexProperty == null ? null
                : new IndexedPropertyLocation(compiler, ast, receiver, indexProperty, objElementType, keyExpr, name);
    }

    /**
     * Get the location of a property of a value whose type is known.
     *
     * @param compiler the compiler
     * @param ast      the pattern or the member
     * @param objType  the type of the value
     * @param name     the name of the property
     * @param receiver pushes the value
     * @return the location or null if the value has no such property
     * @throws Swc4jByteCodeCompilerException if the property exists, but cannot be accessed
     */
    public static ValueLocation ofProperty(
            ByteCodeCompiler compiler,
            ISwc4jAst ast,
            GenericTypeInfo.ElementType objType,
            String name,
            CodePart receiver) throws Swc4jByteCodeCompilerException {
        boolean isIndex = !name.isEmpty() && name.length() < 10 && name.chars().allMatch(Character::isDigit)
                && (name.length() == 1 || name.charAt(0) != '0');
        return ofMember(compiler, ast, objType, name,
                isIndex ? Swc4jAstNumber.create(Integer.parseInt(name)) : null, receiver);
    }

    private static ValueLocation ofStaticMember(
            ByteCodeCompiler compiler, ISwc4jAst ast, String owner, String name) throws Swc4jByteCodeCompilerException {
        MemberResolver memberResolver = compiler.getMemberResolver();
        memberResolver.checkNamespaceMember(ast, owner, name);
        MemberResolver.ResolvedField field = memberResolver.findAccessibleField(ast, owner, name, null);
        if (field != null) {
            if (!field.fieldInfo().isStatic()) {
                throw getException(compiler, ast, "Field '" + name + "' of "
                        + field.owner().replace('/', '.') + " is not static");
            }
            return new StaticFieldLocation(compiler, ast, field, name);
        }
        MemberResolver.ResolvedProperty property = memberResolver.findProperty(owner, name);
        if (property == null || property.propertyInfo().getter() == null) {
            memberResolver.checkPendingMember(owner, name);
        }
        return property == null ? null : PropertyLocation.of(compiler, ast, null, property, name, null);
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
        GenericTypeInfo.ElementType thisType = new GenericTypeInfo.ElementType("L" + currentClass + ";", null);
        CodePart receiver = (code, classWriter) -> ThisUtils.loadThis(compiler, code, classWriter, superPropExpr);
        MemberResolver memberResolver = compiler.getMemberResolver();
        MemberResolver.ResolvedField field = superClass == null ? null
                : memberResolver.findAccessibleField(superPropExpr, superClass, fieldName, null);
        if (field == null) {
            MemberResolver.ResolvedProperty property =
                    superClass == null ? null : memberResolver.findProperty(superClass, fieldName);
            if (property == null) {
                throw getException(compiler, superPropExpr, "Field not found in super hierarchy: " + fieldName);
            }
            return PropertyLocation.of(compiler, superPropExpr, receiver, property, fieldName, thisType);
        }
        if (field.fieldInfo().isStatic()) {
            return new StaticFieldLocation(compiler, superPropExpr, field, fieldName);
        }
        if (context.isStaticContext()) {
            throw getException(compiler, superPropExpr, "Field '" + fieldName + "' is not static");
        }
        return new FieldLocation(compiler, superPropExpr, receiver, field,
                memberResolver.getTypeArguments(thisType, field.owner()));
    }

    /**
     * Get the location that an assignment changes. A check of the old value tells nothing about the new one, so the
     * location has its declared type.
     *
     * @param compiler the compiler
     * @param ast      the expression or the pattern
     * @return the location or null if the expression has no location
     * @throws Swc4jByteCodeCompilerException if the member exists, but cannot be accessed
     */
    public static ValueLocation ofTarget(ByteCodeCompiler compiler, ISwc4jAst ast)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType asserted = null;
        while (true) {
            if (ast instanceof Swc4jAstParenExpr paren) {
                ast = paren.getExpr();
            } else if (ast instanceof Swc4jAstTsNonNullExpr assertion) {
                ast = assertion.getExpr();
            } else if (ast instanceof Swc4jAstTsAsExpr assertion) {
                if (asserted == null) {
                    asserted = compiler.getTypeResolver().toValueType(assertion.getTypeAnn());
                }
                ast = assertion.getExpr();
            } else if (ast instanceof Swc4jAstTsTypeAssertion assertion) {
                if (asserted == null) {
                    asserted = compiler.getTypeResolver().toValueType(assertion.getTypeAnn());
                }
                ast = assertion.getExpr();
            } else if (ast instanceof Swc4jAstTsSatisfiesExpr assertion) {
                ast = assertion.getExpr();
            } else {
                break;
            }
        }
        ValueLocation location = of(compiler, ast);
        if (ast instanceof Swc4jAstMemberExpr memberExpr && getClassReference(compiler, memberExpr.getObj()) == null) {
            checkWritable(compiler, memberExpr);
        }
        ValueLocation target = location instanceof NarrowedLocation narrowed ? narrowed.location : location;
        return target == null || asserted == null || !ArithmeticUtils.isErased(compiler, target.getType())
                ? target : new NarrowedLocation(target, asserted);
    }

    private static ValueLocation ofVariable(ByteCodeCompiler compiler, ISwc4jAst ast, String name)
            throws Swc4jByteCodeCompilerException {
        String type = compiler.getMemory().getCompilationContext().getInferredType(name, null);
        if (TypeResolver.TYPE_PENDING.equals(type)) {
            throw new PendingTypeException("the variable " + name);
        }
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
     * Convert the value on the stack that is assigned to the location.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param ast         the AST node to report an error at
     * @param type        the type of the value
     * @throws Swc4jByteCodeCompilerException if the value has another type
     */
    public void convertAssignedValue(CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String type)
            throws Swc4jByteCodeCompilerException {
        ValueConversionUtils.convert(compiler, code, classWriter, ast, type, getType());
    }

    /**
     * Convert the stored value to the type that the program sees.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @param storedType  the type in the class file
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    protected final void convertLoadedValue(CodeBuilder code, ClassWriter classWriter, String storedType)
            throws Swc4jByteCodeCompilerException {
        if (!storedType.equals(getType())) {
            ValueConversionUtils.convertElement(compiler, code, classWriter, ast, storedType, getType());
        }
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
     * Get the type of the value with all its information.
     *
     * @return the type
     */
    public GenericTypeInfo.ElementType getElementType() {
        return elementType;
    }

    /**
     * Get the declared content of the value if it is a collection.
     *
     * @return the type info or null
     */
    public GenericTypeInfo getGenericTypeInfo() {
        return elementType.genericTypeInfo();
    }

    /**
     * Get the declaration of a variable or a field whose type was inferred from its initializer.
     *
     * @return the declaration or null if the type was declared or cannot change
     */
    public ISwc4jAst getInferredDeclaration() {
        return null;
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
        return elementType.type();
    }

    /**
     * Does the location check the assigned value before it is converted.
     *
     * @return true : yes, false : no
     */
    public boolean isCheckingValue() {
        return false;
    }

    /**
     * Check if the location can contain values of any type.
     *
     * @return true for the elements of lists and maps without declared types
     */
    public boolean isErased() {
        return false;
    }

    /**
     * An optional method of an interface, whose value is null if the object does not have it.
     */
    public boolean isOptionalMethod() {
        return this instanceof OptionalMethodLocation;
    }

    private static final class OptionalMethodLocation extends ReceiverLocation {
        private final String name;

        private OptionalMethodLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String name,
                GenericTypeInfo.ElementType elementType) {
            super(compiler, ast, receiver, elementType);
            this.name = name;
        }

        private static OptionalMethodLocation of(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String owner,
                String name,
                GenericTypeInfo.ElementType objType) throws Swc4jByteCodeCompilerException {
            JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
            if (typeInfo == null || !typeInfo.isDeclaredInTypeScript() || !typeInfo.isInterface()) {
                return null;
            }
            for (MemberResolver.ResolvedMethod method : compiler.getMemberResolver().getMethods(owner, name)) {
                JavaTypeInfo ownerTypeInfo =
                        compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
                if (ownerTypeInfo != null && ownerTypeInfo.isOptionalMethod(method.methodInfo())) {
                    return new OptionalMethodLocation(compiler, ast, receiver, name,
                            compiler.getFunctionTypeResolver().getFunctionType(method.methodInfo())
                                    .substitute(compiler.getMemberResolver().getTypeArguments(objType, method.owner())));
                }
            }
            return null;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            throw getException(compiler, ast, "Cannot assign to the method " + name + ". Declare it as a property");
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            code.ldc(classWriter.getConstantPool().addString(name));
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    OBJECT_API_UTILS, "getMember", OBJECT_OBJECT__OBJECT));
            convertLoadedValue(code, classWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            checkAssignable();
        }
    }

    private static final class ArrayElementLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;
        private final String storedType;

        private ArrayElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                String arrayType,
                GenericTypeInfo arrayTypeInfo,
                ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver, getElementType(compiler, arrayType, arrayTypeInfo));
            this.keyExpr = keyExpr;
            storedType = TypeConversionUtils.getArrayElementType(arrayType);
        }

        private static GenericTypeInfo.ElementType getElementType(
                ByteCodeCompiler compiler, String arrayType, GenericTypeInfo arrayTypeInfo) {
            String type = TypeConversionUtils.getArrayElementType(arrayType);
            GenericTypeInfo.ElementType elementType = arrayTypeInfo == null ? null : arrayTypeInfo.getElementType();
            return elementType == null ? new GenericTypeInfo.ElementType(type, null)
                    : new GenericTypeInfo.ElementType(!TypeConversionUtils.isPrimitiveType(type)
                    && ClassHierarchyUtils.isAssignable(compiler, elementType.getBoxedType(), type)
                    ? elementType.getBoxedType() : type, elementType.genericTypeInfo());
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr, true);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            CodeGeneratorUtils.loadArrayElement(code, storedType);
            convertLoadedValue(code, classWriter, storedType);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            CodeGeneratorUtils.storeArrayElement(code, storedType);
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }
    }

    private static final class CharacterLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;

        private CharacterLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver, new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null));
            this.keyExpr = keyExpr;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            throw getException(compiler, ast, "Cannot assign to a character of a string, because strings are immutable");
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr, false);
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
        private final boolean isErased;
        private final boolean isMap;
        private final ISwc4jAstExpr keyExpr;
        private final String keyType;
        private final String name;

        private EntryLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                GenericTypeInfo.ElementType objType,
                ISwc4jAstExpr keyExpr,
                String name) throws Swc4jByteCodeCompilerException {
            super(compiler, ast, receiver, getEntryType(compiler, ast, objType, keyExpr, name));
            this.keyExpr = keyExpr;
            this.name = name;
            GenericTypeInfo objTypeInfo = objType.genericTypeInfo();
            Map<String, GenericTypeInfo.ElementType> members = objTypeInfo == null ? null : objTypeInfo.getMembers();
            isErased = objTypeInfo == null || !objTypeInfo.isRecord() && (members == null || !members.containsKey(name));
            // Numeric records may be views of JSON objects with string keys.
            isMap = !ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType.type())
                    && (objTypeInfo == null || !objTypeInfo.isRecord()
                    || ConstantJavaType.LJAVA_LANG_STRING.equals(objTypeInfo.getKeyType()));
            // The runtime helper knows the kind of the object, and the keys of objects are strings
            keyType = !isMap ? null : members != null ? ConstantJavaType.LJAVA_LANG_STRING
                    : objTypeInfo == null ? null : objTypeInfo.getKeyType();
        }

        private static GenericTypeInfo.ElementType getEntryType(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                GenericTypeInfo.ElementType objType,
                ISwc4jAstExpr keyExpr,
                String name) throws Swc4jByteCodeCompilerException {
            GenericTypeInfo objTypeInfo = objType.genericTypeInfo();
            if (objTypeInfo == null) {
                return GenericTypeInfo.ElementType.OBJECT;
            }
            Map<String, GenericTypeInfo.ElementType> members = objTypeInfo.getMembers();
            GenericTypeInfo.ElementType keyType = name != null || keyExpr == null || objTypeInfo.isRecord()
                    ? null : compiler.getTypeResolver().inferElementType(keyExpr);
            if (keyType != null && keyType.genericTypeInfo() != null) {
                // The type of the key names the members
                GenericTypeInfo.ElementType indexedType = compiler.getTypeResolver().getIndexedType(objType, keyType);
                return new GenericTypeInfo.ElementType(indexedType.getBoxedType(), indexedType.genericTypeInfo());
            }
            GenericTypeInfo.ElementType entryType = members != null ? name == null ? null : members.get(name)
                    : objTypeInfo.isRecord() ? objTypeInfo.getElementType() : null;
            if (entryType == null && members == null && name != null
                    && objTypeInfo.getKind() == GenericTypeInfo.Kind.UNION) {
                // The common type of the member in all classes of the union
                for (GenericTypeInfo.ElementType unionType : objTypeInfo.getElementTypes()) {
                    ValueLocation location = ConstantJavaType.LJAVA_LANG_OBJECT.equals(unionType.type())
                            && unionType.genericTypeInfo() == null ? null
                            : ofMember(compiler, ast, unionType, name, null, (code, classWriter) -> {
                    });
                    if (location != null) {
                        entryType = compiler.getTypeResolver().getCommonType(entryType, location.elementType);
                    }
                }
            }
            return entryType == null ? GenericTypeInfo.ElementType.OBJECT
                    : new GenericTypeInfo.ElementType(entryType.getBoxedType(), entryType.genericTypeInfo());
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
            if (isMap && (keyType != null || keyExpr == null)) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, ConstantJavaMethod.METHOD_GET,
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
            } else {
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getMember", OBJECT_OBJECT__OBJECT));
            }
            convertLoadedValue(code, classWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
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
            return isErased;
        }
    }

    private static final class ErrorPropertyLocation extends ReceiverLocation {
        private final String name;

        private ErrorPropertyLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, String name) {
            super(compiler, ast, receiver, new GenericTypeInfo.ElementType(ErrorApiUtils.getPropertyType(name), null));
            this.name = name;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (!ErrorApiUtils.isAssignable(name)) {
                throw getException(compiler, ast, "Cannot assign to the property " + name + " of an exception");
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(ERROR_API_UTILS,
                    ErrorApiUtils.getMethodName(name), "(Ljava/lang/Throwable;)" + getType()));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            checkAssignable();
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ERROR_API_UTILS, JvmNameUtils.getSetterName(name), "(Ljava/lang/Throwable;" + getType() + ")V"));
        }
    }

    private static final class FieldLocation extends ReceiverLocation {
        private final MemberResolver.ResolvedField field;
        private final MemberResolver.ResolvedField storedField;

        private FieldLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedField field,
                Map<Object, GenericTypeInfo.ElementType> typeArguments) {
            super(compiler, ast, receiver, getViewType(compiler, new GenericTypeInfo.ElementType(
                    field.fieldInfo().descriptor(), field.fieldInfo().genericTypeInfo()), typeArguments));
            this.field = field;
            storedField = field.getStoredField();
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            CompilationContext context = compiler.getMemory().getCompilationContext();
            // The constructor of the same class initializes a read-only field through this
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
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, storedField, false);
            convertLoadedValue(code, classWriter, storedField.fieldInfo().descriptor());
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            ValueConversionUtils.convert(
                    compiler, code, classWriter, ast, getType(), storedField.fieldInfo().descriptor());
            MemberAccessorUtils.generateFieldAccess(compiler, code, classWriter, ast, storedField, true);
        }

        @Override
        public ISwc4jAst getInferredDeclaration() {
            return field.fieldInfo().declaration();
        }
    }

    private static final class IndexedPropertyLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;
        private final String keyType;
        private final String name;
        private final MemberResolver.ResolvedProperty property;

        private IndexedPropertyLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedProperty property,
                GenericTypeInfo.ElementType objType,
                ISwc4jAstExpr keyExpr,
                String name) {
            super(compiler, ast, receiver, getViewType(compiler, property.propertyInfo().getter().getReturnElementType(),
                    compiler.getMemberResolver().getTypeArguments(objType, property.owner())));
            this.property = property;
            this.keyExpr = keyExpr;
            this.name = name;
            keyType = ScoreUtils.parseParameterDescriptors(property.propertyInfo().getter().descriptor()).get(0);
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (property.propertyInfo().setter() == null) {
                throw getException(compiler, ast, "Cannot assign to an entry of "
                        + property.owner().replace('/', '.') + ", because its index signature is read-only");
            }
        }

        private void generateCall(CodeBuilder code, ClassWriter classWriter, MethodInfo methodInfo)
                throws Swc4jByteCodeCompilerException {
            CallUtils.generateInvocation(compiler, code, classWriter, ast,
                    new MemberResolver.ResolvedMethod(property.owner(), methodInfo, property.isInterface()));
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (keyExpr == null) {
                code.ldc(classWriter.getConstantPool().addString(name));
                ValueConversionUtils.convert(
                        compiler, code, classWriter, ast, ConstantJavaType.LJAVA_LANG_STRING, keyType);
            } else {
                generateRecordKey(compiler, code, classWriter, keyExpr, keyType);
                ValueConversionUtils.convert(compiler, code, classWriter, ast, code.getTopType(), keyType);
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MethodInfo getter = property.propertyInfo().getter();
            generateCall(code, classWriter, getter);
            convertLoadedValue(code, classWriter, getter.returnType());
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            MethodInfo setter = property.propertyInfo().setter();
            ValueConversionUtils.convert(compiler, code, classWriter, ast, getType(),
                    ScoreUtils.parseParameterDescriptors(setter.descriptor()).get(1));
            generateCall(code, classWriter, setter);
        }

        @Override
        public int getPrefixSize() {
            // A long or a double occupies two slots, which no duplication of a value with two slots supports
            return 1 + CodeGeneratorUtils.getSlotSize(keyType);
        }
    }

    private static final class LengthLocation extends ReceiverLocation {
        private final String objType;

        private LengthLocation(ByteCodeCompiler compiler, ISwc4jAst ast, CodePart receiver, String objType) {
            super(compiler, ast, receiver, new GenericTypeInfo.ElementType(ConstantJavaType.ABBR_INTEGER, null));
            this.objType = objType;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                throw getException(compiler, ast, "Cannot set length on Java array - array size is fixed");
            }
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)
                    || ValueConversionUtils.getEnumValueType(compiler, objType) != null) {
                throw getException(compiler, ast, "Cannot set the length of a string");
            }
        }

        @Override
        public void convertAssignedValue(CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, String type)
                throws Swc4jByteCodeCompilerException {
            if (!ArithmeticUtils.isFloatingPoint(type) && !ArithmeticUtils.isErased(compiler, type)) {
                super.convertAssignedValue(code, classWriter, ast, type);
                return;
            }
            // The number can have a fraction, which is no length
            ValueConversionUtils.convert(compiler, code, classWriter, ast, type, ConstantJavaType.LJAVA_LANG_OBJECT);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, "toLength", "(Ljava/lang/Object;)I"));
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            var cp = classWriter.getConstantPool();
            boolean isEnum = ValueConversionUtils.getEnumValueType(compiler, objType) != null;
            if (isEnum) {
                // A member of an enum is used like its value
                ValueConversionUtils.convert(
                        compiler, code, classWriter, ast, objType, ConstantJavaType.LJAVA_LANG_STRING);
            }
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                code.arraylength();
            } else if (isEnum || ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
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

        @Override
        public boolean isCheckingValue() {
            return true;
        }
    }

    private static final class ListElementLocation extends ReceiverLocation {
        private final boolean isErased;
        private final ISwc4jAstExpr keyExpr;
        private final int requiredLength;

        private ListElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                GenericTypeInfo listTypeInfo,
                ISwc4jAstExpr keyExpr) {
            super(compiler, ast, receiver, getElementType(listTypeInfo, keyExpr));
            this.keyExpr = keyExpr;
            isErased = listTypeInfo == null || !listTypeInfo.isArray();
            requiredLength = !isErased && listTypeInfo.isTuple() ? listTypeInfo.getRequiredParameterCount() : 0;
        }

        private static GenericTypeInfo.ElementType getElementType(
                GenericTypeInfo listTypeInfo, ISwc4jAstExpr keyExpr) {
            if (listTypeInfo == null || !listTypeInfo.isArray()) {
                return GenericTypeInfo.ElementType.OBJECT;
            }
            // Only a constant index selects an element type of a tuple
            BigDecimal index = listTypeInfo.isTuple() ? ConstantUtils.getNumber(keyExpr) : null;
            Integer position = index == null ? null : ConstantUtils.toInt(index);
            GenericTypeInfo.ElementType elementType = position == null || position < 0
                    ? listTypeInfo.getElementType() : listTypeInfo.getElementType(position);
            return elementType == null ? GenericTypeInfo.ElementType.OBJECT
                    : new GenericTypeInfo.ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            generateIndex(compiler, code, classWriter, keyExpr, false);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            var cp = classWriter.getConstantPool();
            if (requiredLength > 0) {
                CodeGeneratorUtils.loadInt(code, classWriter, requiredLength);
                code.invokestatic(cp.addMethodRef(ARRAY_LIST_API_UTILS, "getTupleElement", "(Ljava/util/List;II)Ljava/lang/Object;"));
            } else {
                code.invokestatic(cp.addMethodRef(ARRAY_LIST_API_UTILS, ConstantJavaMethod.METHOD_GET, "(Ljava/util/List;I)Ljava/lang/Object;"));
            }
            convertLoadedValue(code, classWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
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
            return isErased;
        }
    }

    /**
     * A location to which a type guard gave a more specific type.
     */
    private static final class NarrowedLocation extends ValueLocation {
        private final ValueLocation location;

        private NarrowedLocation(ValueLocation location, GenericTypeInfo.ElementType elementType) {
            super(location.compiler, location.ast, elementType);
            this.location = location;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            location.checkAssignable();
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            location.generateKey(code, classWriter);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            location.generateLoad(code, classWriter);
            convertLoadedValue(code, classWriter, location.getType());
        }

        @Override
        public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            location.generateReceiver(code, classWriter);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            // A member of an enum is stored as its value, which has the narrowed type
            ValueConversionUtils.convert(compiler, code, classWriter, ast, getType(), location.getType());
            location.generateStore(code, classWriter);
        }

        @Override
        public int getPrefixSize() {
            return location.getPrefixSize();
        }
    }

    private static final class PropertyLocation extends ReceiverLocation {
        private final MethodInfo getter;
        private final boolean isStatic;
        private final String name;
        private final MemberResolver.ResolvedProperty property;
        private final String receiverType;
        private final MethodInfo setter;

        private PropertyLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedProperty property,
                String name,
                GenericTypeInfo.ElementType elementType,
                String receiverType,
                boolean isStatic) {
            super(compiler, ast, receiver, elementType);
            this.property = property;
            this.name = name;
            this.receiverType = receiverType;
            this.isStatic = isStatic;
            getter = property.propertyInfo().getter();
            setter = property.propertyInfo().setter();
        }

        private static PropertyLocation of(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                CodePart receiver,
                MemberResolver.ResolvedProperty property,
                String name,
                GenericTypeInfo.ElementType objType) throws Swc4jByteCodeCompilerException {
            MethodInfo getter = property.propertyInfo().getter();
            MethodInfo setter = property.propertyInfo().setter();
            boolean isStatic = (getter == null ? setter : getter).isStatic();
            if (isStatic != (receiver == null) && !(ast instanceof Swc4jAstSuperPropExpr)) {
                throw getException(compiler, ast, "Property '" + name + "' of "
                        + property.owner().replace('/', '.') + (isStatic ? " is static" : " is not static"));
            }
            GenericTypeInfo.ElementType elementType = getter != null ? getter.getReturnElementType()
                    : new GenericTypeInfo.ElementType(ScoreUtils.parseParameterDescriptors(setter.descriptor()).get(0),
                    setter.signature().getParameterTypeInfo(0));
            return new PropertyLocation(compiler, ast, receiver, property, name, getViewType(compiler, elementType,
                    objType == null ? Map.of() : compiler.getMemberResolver().getTypeArguments(objType, property.owner())),
                    objType == null || ast instanceof Swc4jAstSuperPropExpr ? null : objType.type(), isStatic);
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (setter == null) {
                throw getException(compiler, ast, "Cannot assign to '" + name + "' because it is a read-only property");
            }
            compiler.getMemberResolver().checkAccess(ast, setter.access(), property.owner(), name, receiverType);
        }

        private void generateCall(CodeBuilder code, ClassWriter classWriter, MethodInfo methodInfo)
                throws Swc4jByteCodeCompilerException {
            MemberResolver.ResolvedMethod method =
                    new MemberResolver.ResolvedMethod(property.owner(), methodInfo, property.isInterface());
            if (ast instanceof Swc4jAstSuperPropExpr) {
                // The accessor of the superclass runs, even if this class overrides it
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
            compiler.getMemberResolver().checkAccess(ast, getter.access(), property.owner(), name, receiverType);
            generateCall(code, classWriter, getter);
            convertLoadedValue(code, classWriter, getter.returnType());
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
                GenericTypeInfo.ElementType elementType) {
            super(compiler, ast, elementType);
            this.receiver = receiver;
        }

        /**
         * Push an index as an int. An index that is no non-negative integer becomes -1.
         */
        protected static void generateIndex(
                ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAstExpr keyExpr, boolean javaArray)
                throws Swc4jByteCodeCompilerException {
            var cp = classWriter.getConstantPool();
            String keyType = compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
            String primitiveType = TypeConversionUtils.getPrimitiveType(keyType);
            switch (primitiveType) {
                case ConstantJavaType.ABBR_LONG -> {
                    ValueConversionUtils.convert(compiler, code, classWriter, keyExpr, keyType, primitiveType);
                    if (javaArray) {
                        code.invokestatic(cp.addMethodRef(ConstantJavaType.JAVA_LANG_MATH, "toIntExact", "(J)I"));
                    } else {
                        code.l2d();
                        code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "toIndex", "(D)I"));
                    }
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

        /**
         * Get the type of a member for the type arguments of its receiver.
         */
        protected static GenericTypeInfo.ElementType getViewType(
                ByteCodeCompiler compiler,
                GenericTypeInfo.ElementType elementType,
                Map<Object, GenericTypeInfo.ElementType> typeArguments) {
            GenericTypeInfo.ElementType viewType = elementType.substitute(typeArguments);
            // A class file can only hold an object where the type parameter is used
            return viewType == elementType || viewType.type().equals(elementType.type()) ? viewType
                    : new GenericTypeInfo.ElementType(viewType.getBoxedType(), viewType.genericTypeInfo());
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
            super(compiler, ast, new GenericTypeInfo.ElementType(
                    field.fieldInfo().descriptor(), field.fieldInfo().genericTypeInfo()));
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
            // A static block of the same class can initialize a read-only field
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

        @Override
        public ISwc4jAst getInferredDeclaration() {
            return field.fieldInfo().declaration();
        }
    }

    private static final class VariableLocation extends ValueLocation {
        private final String name;

        private VariableLocation(ByteCodeCompiler compiler, ISwc4jAst ast, String name, String type) {
            super(compiler, ast, new GenericTypeInfo.ElementType(type,
                    compiler.getMemory().getCompilationContext().getVariableDetails(name).genericTypeInfo()));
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

        @Override
        public ISwc4jAst getInferredDeclaration() {
            return compiler.getMemory().getCompilationContext().getVariableDetails(name).declaration();
        }
    }

    /**
     * Pushes the object that has the member.
     */
    @FunctionalInterface
    public interface CodePart {
        /**
         * Generate the code.
         *
         * @param code        the code builder
         * @param classWriter the class writer
         * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
         */
        void generate(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException;
    }
}
