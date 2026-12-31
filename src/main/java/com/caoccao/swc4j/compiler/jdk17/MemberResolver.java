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

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.enums.Swc4jAstTsKeywordTypeKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsKeywordType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralTypeUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.LiteralUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueConversionUtils;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Finds the field, the method or the constructor that a name refers to, in the classes of the program and
 * in the Java classes.
 * <p>
 * An overload is selected in phases, as in Java: a method that needs less conversions wins, and the most specific
 * method wins within a phase. The phases after the variable arguments do not exist in Java.
 */
public final class MemberResolver {
    /**
     * The order of the numeric types by the values that they can hold.
     */
    private static final String NUMERIC_TYPES = "BSCIJFD";
    /**
     * The arguments have an erased type, so they need casts that can fail.
     */
    private static final int PHASE_CAST = 5;
    /**
     * A literal gets the type of the parameter, e.g. an array literal becomes a Java array.
     */
    private static final int PHASE_LITERAL = 4;
    /**
     * The arguments are boxed, unboxed or adapted to another functional interface.
     */
    private static final int PHASE_LOOSE = 2;
    private static final int PHASE_NONE = 0;
    /**
     * The arguments are subtypes or need a widening conversion only.
     */
    private static final int PHASE_STRICT = 1;
    private static final int PHASE_VAR_ARGS = 3;
    private static final int PHASE_VAR_ARGS_CAST = 6;
    private final ByteCodeCompiler compiler;

    /**
     * Instantiates a new member resolver.
     *
     * @param compiler the compiler
     */
    public MemberResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    private static String getPackageName(String internalName) {
        return internalName.substring(0, Math.max(0, internalName.lastIndexOf('/')));
    }

    private static String getParameterDescriptor(Class<?>[] parameterTypes) {
        StringBuilder descriptor = new StringBuilder("(");
        for (Class<?> parameterType : parameterTypes) {
            descriptor.append(parameterType.descriptorString());
        }
        return descriptor.append(')').toString();
    }

    /**
     * Get the name of a private member (#name) in the registry. It cannot be the name of an ordinary member.
     *
     * @param name the name without the leading #
     * @return the name in the registry
     */
    public static String getPrivateName(String name) {
        return "#" + name;
    }

    private static boolean isWidening(String fromType, String toType) {
        int fromIndex = NUMERIC_TYPES.indexOf(fromType);
        int toIndex = NUMERIC_TYPES.indexOf(toType);
        // char is not a wider type than byte and short
        return fromType.equals(toType)
                || fromIndex >= 0 && fromIndex < toIndex && !ConstantJavaType.ABBR_CHARACTER.equals(toType);
    }

    /**
     * Get the method info of a Java method.
     *
     * @param method the method
     * @return the method info
     */
    public static MethodInfo toMethodInfo(Method method) {
        int modifiers = method.getModifiers();
        String returnType = method.getReturnType().descriptorString();
        return new MethodInfo(
                method.getName(),
                getParameterDescriptor(method.getParameterTypes()) + returnType,
                returnType,
                Modifier.isStatic(modifiers),
                method.isVarArgs(),
                Modifier.isAbstract(modifiers),
                Modifier.isPublic(modifiers) ? MemberAccess.PUBLIC : MemberAccess.PROTECTED,
                JavaGenericsUtils.getSignature(method));
    }

    private void addMethods(List<ResolvedMethod> methods, String owner, List<MethodInfo> methodInfos) {
        boolean isInterface = ClassHierarchyUtils.isInterface(compiler, owner);
        for (MethodInfo methodInfo : methodInfos) {
            boolean overridden = false;
            for (int i = 0; i < methods.size() && !overridden; i++) {
                MethodInfo other = methods.get(i).methodInfo();
                if (other.getParameterDescriptor().equals(methodInfo.getParameterDescriptor())) {
                    overridden = true;
                    // A bridge method of the same class has a less specific return type
                    if (methods.get(i).owner().equals(owner)
                            && isMoreSpecific(methodInfo.returnType(), other.returnType())) {
                        methods.set(i, new ResolvedMethod(owner, methodInfo, isInterface));
                    }
                }
            }
            if (!overridden) {
                methods.add(new ResolvedMethod(owner, methodInfo, isInterface));
            }
        }
    }

    /**
     * Check if a member can be used at the current position.
     *
     * @param access       the access of the member
     * @param owner        the internal name of the class that declares it
     * @param receiverType the static type of the object, or null for a static member and for super
     */
    private boolean canAccess(MemberAccess access, String owner, String receiverType) {
        if (access == MemberAccess.PUBLIC) {
            return true;
        }
        String currentClass = compiler.getMemory().getCompilationContext().getLexicalClassInternalName();
        if (currentClass == null || currentClass.equals(owner)) {
            return true;
        }
        if (access != MemberAccess.PROTECTED) {
            return false;
        }
        if (getPackageName(currentClass).equals(getPackageName(owner))) {
            return true;
        }
        // A class of another package can use the member on objects of its own type only
        String currentType = "L" + currentClass + ";";
        return ClassHierarchyUtils.isAssignable(compiler, currentType, "L" + owner + ";")
                && (receiverType == null || ClassHierarchyUtils.isAssignable(compiler, receiverType, currentType));
    }

    /**
     * Check that the current class can access a member.
     *
     * @param ast          the access
     * @param access       the declared access
     * @param owner        the internal name of the class that declares the member
     * @param name         the name of the member
     * @param receiverType the type of the receiver or null for a static member and for super
     * @throws Swc4jByteCodeCompilerException if the member is not accessible
     */
    public void checkAccess(ISwc4jAst ast, MemberAccess access, String owner, String name, String receiverType)
            throws Swc4jByteCodeCompilerException {
        if (!canAccess(access, owner, receiverType)) {
            throw getException(ast, (access == MemberAccess.PRIVATE ? "Private" : "Protected") + " member '" + name
                    + "' of " + owner.replace('/', '.') + " is not accessible here");
        }
    }

    /**
     * Check that a function or a variable of a namespace is visible in the current namespace.
     *
     * @param ast   the access
     * @param owner the internal name of the class
     * @param name  the name of the member
     * @throws Swc4jByteCodeCompilerException if the namespace does not export the member
     */
    public void checkNamespaceMember(ISwc4jAst ast, String owner, String name) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isHiddenName(name) && !compiler.getMemory().getScopedJavaTypeRegistry()
                .isVisible(false, typeInfo.getPackageName())) {
            throw getException(ast, "The namespace " + typeInfo.getPackageName() + " does not export " + name);
        }
    }

    /**
     * Report that the type of a member of a class is not known yet, so the types that depend on it are inferred later.
     *
     * @param owner the internal name of the class
     * @param name  the name of the member
     */
    public void checkPendingMember(String owner, String name) {
        for (String type = owner; type != null; type = ClassHierarchyUtils.getSuperClass(compiler, type)) {
            JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(type);
            if (typeInfo != null && typeInfo.isPendingMethod(name)) {
                throw new PendingTypeException(name);
            }
        }
    }

    private void collectMethods(String owner, String name, List<ResolvedMethod> methods, Set<String> visited) {
        if (!visited.add(owner)) {
            return;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            addMethods(methods, owner, typeInfo.getMethodOverloads(name));
            for (String superType : ClassHierarchyUtils.getSuperTypes(compiler, owner)) {
                collectMethods(superType, name, methods, visited);
            }
            // The methods of Object can be called on interfaces, too. A method such as notify() of the program is another
            // one.
            if (methods.isEmpty() || !AccessorNameResolver.isFinalMethodName(name)) {
                collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, name, methods, visited);
            }
            return;
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz == null) {
            return;
        }
        List<MethodInfo> methodInfos = new ArrayList<>();
        for (Method method : clazz.getMethods()) {
            if (method.getName().equals(name)) {
                methodInfos.add(toMethodInfo(method));
            }
        }
        for (Class<?> superClass = clazz; superClass != null; superClass = superClass.getSuperclass()) {
            for (Method method : superClass.getDeclaredMethods()) {
                if (method.getName().equals(name) && Modifier.isProtected(method.getModifiers())) {
                    methodInfos.add(toMethodInfo(method));
                }
            }
        }
        addMethods(methods, owner, methodInfos);
        if (clazz.isInterface()) {
            collectMethods(ConstantJavaType.JAVA_LANG_OBJECT, name, methods, visited);
        }
    }

    /**
     * Find a field and check that it can be used at the current position.
     *
     * @param ast          the expression that uses the field
     * @param owner        the internal name of the class
     * @param name         the name of the field
     * @param receiverType the static type of the object, or null for a static member and for super
     * @return the field or null if there is none
     * @throws Swc4jByteCodeCompilerException if the field is not accessible
     */
    public ResolvedField findAccessibleField(ISwc4jAst ast, String owner, String name, String receiverType)
            throws Swc4jByteCodeCompilerException {
        ResolvedField field = findField(owner, name);
        if (field != null && field.fieldInfo().descriptor() == null) {
            // The type of the initializer is not known yet
            throw new PendingTypeException(name);
        }
        if (field != null) {
            checkAccess(ast, field.fieldInfo().access(), field.owner(), name, receiverType);
        }
        return field;
    }

    /**
     * Find the constructor that matches the arguments best.
     *
     * @param ast         the expression that calls the constructor
     * @param owner       the internal name of the class
     * @param args        the arguments
     * @param isDelegated true if a constructor calls it by super() or this()
     * @return the constructor or null if no constructor matches
     * @throws Swc4jByteCodeCompilerException if the constructor is not accessible or if the call is ambiguous
     */
    public ResolvedMethod findConstructor(ISwc4jAst ast, String owner, List<Argument> args, boolean isDelegated)
            throws Swc4jByteCodeCompilerException {
        List<ResolvedMethod> constructors = new ArrayList<>();
        for (MethodInfo methodInfo : getConstructors(owner)) {
            constructors.add(new ResolvedMethod(owner, methodInfo, false));
        }
        // A protected constructor of another package can only be called by super(), so new passes a type
        // that is no subclass
        return select(ast, constructors, ConstantJavaMethod.METHOD_INIT, args,
                isDelegated ? null : ConstantJavaType.LJAVA_LANG_OBJECT);
    }

    /**
     * Find a field in a class, its superclasses and its interfaces.
     *
     * @param owner the internal name of the class
     * @param name  the name of the field
     * @return the field or null if there is none
     */
    public ResolvedField findField(String owner, String name) {
        return findField(owner, name, new HashSet<>());
    }

    private ResolvedField findField(String owner, String name, Set<String> visited) {
        if (!visited.add(owner)) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
            return findJavaField(owner, name);
        }
        FieldInfo fieldInfo = typeInfo.getField(name);
        if (fieldInfo != null) {
            return new ResolvedField(owner, fieldInfo);
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            ResolvedField field = findField(parentTypeInfo.getInternalName(), name, visited);
            if (field != null) {
                return field;
            }
        }
        return null;
    }

    /**
     * Find the index signature of a class or one of its superclasses.
     *
     * @param owner the internal name of the class
     * @return the types of the keys and the values, or null if there is no index signature
     */
    public GenericTypeInfo findIndexTypeInfo(String owner) {
        for (String type = owner; type != null; type = ClassHierarchyUtils.getSuperClass(compiler, type)) {
            JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(type);
            if (typeInfo == null || !typeInfo.isDeclaredInTypeScript() || typeInfo.isInterface()) {
                return null;
            }
            if (typeInfo.getIndexTypeInfo() != null) {
                return typeInfo.getIndexTypeInfo();
            }
        }
        return null;
    }

    private ResolvedField findJavaField(String owner, String name) {
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz == null) {
            return null;
        }
        Field field = null;
        try {
            field = clazz.getField(name);
        } catch (NoSuchFieldException e) {
            // Only public fields are found so far
            for (Class<?> superClass = clazz; field == null && superClass != null; superClass = superClass.getSuperclass()) {
                field = Arrays.stream(superClass.getDeclaredFields()).filter(declaredField ->
                                declaredField.getName().equals(name) && Modifier.isProtected(declaredField.getModifiers()))
                        .findFirst().orElse(null);
            }
        }
        if (field == null) {
            return null;
        }
        int modifiers = field.getModifiers();
        return new ResolvedField(field.getDeclaringClass().getName().replace('.', '/'), new FieldInfo(
                name, field.getType().descriptorString(), Modifier.isStatic(modifiers), Optional.empty(),
                Modifier.isPublic(modifiers) ? MemberAccess.PUBLIC : MemberAccess.PROTECTED,
                Modifier.isFinal(modifiers), null, null, null));
    }

    /**
     * Find the method that matches the arguments best.
     *
     * @param ast          the expression that calls the method
     * @param owner        the internal name of the class
     * @param name         the name of the method
     * @param args         the arguments
     * @param receiverType the static type of the object, or null for a static call and for super
     * @return the method or null if no method matches
     * @throws Swc4jByteCodeCompilerException if the method is not accessible or if the call is ambiguous
     */
    public ResolvedMethod findMethod(
            ISwc4jAst ast, String owner, String name, List<Argument> args, String receiverType)
            throws Swc4jByteCodeCompilerException {
        return findMethod(ast, getMethods(owner, name), name, args, receiverType);
    }

    /** Resolve calls and references against their candidate set, retaining declared overload checks. */
    ResolvedMethod findMethod(ISwc4jAst ast, List<ResolvedMethod> methods, String name, List<Argument> args, String receiverType)
            throws Swc4jByteCodeCompilerException {
        ResolvedMethod method = select(ast, methods, name, args, receiverType);
        if (method != null && method.methodInfo().isAbstract() && ast instanceof Swc4jAstCallExpr call
                && call.getCallee() instanceof Swc4jAstSuperPropExpr) {
            var implementation = select(ast, methods.stream().filter(candidate -> !candidate.methodInfo().isAbstract()).toList(),
                    name, args, receiverType);
            if (implementation != null) {
                method = implementation;
            }
        }
        if (method == null) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(method.owner());
        if (typeInfo != null && typeInfo.isInterface()) {
            // An interface has no implementation signature. Dispatch to the actual descriptor of
            // the matching declaration, including overloads whose erased parameters coincide.
            String params = method.methodInfo().getParameterDescriptor();
            var signatures = typeInfo.getMethodOverloads(name).stream()
                    .filter(signature -> signature.getParameterDescriptor().equals(params)).toList();
            if (signatures.size() > 1) {
                for (MethodInfo signature : signatures) {
                    if (matchArguments(null, signature, args) != ArgumentMatch.NONE) {
                        return new ResolvedMethod(method.owner(), signature, true);
                    }
                }
                throw getException(ast, "No overload of " + name + " accepts these arguments");
            }
        }
        var declarations = typeInfo == null ? null : typeInfo.getDeclaredOverloads().get(name);
        if (declarations == null) {
            return method;
        }
        // Only a declared signature is visible to the caller. The implementation supplies the JVM descriptor.
        // An erased argument can select different signatures at runtime. Keep the implementation result
        // when there is no unique declaration for such a call.
        boolean dynamic = false;
        for (Argument arg : args) {
            if (arg.expr() == null || Argument.TYPE_FUNCTION.equals(arg.type()) || arg.isNull()) {
                continue;
            }
            var actual = compiler.getTypeResolver().inferElementType(arg.expr());
            var info = actual.genericTypeInfo();
            if (hasUnknownArgument(actual, new HashSet<>())
                    || ClassHierarchyUtils.isAssignable(compiler, arg.type(), ConstantJavaType.LJAVA_UTIL_LIST)
                    && (info == null || info.getElementType() == null)) {
                dynamic = true;
                break;
            }
        }
        ResolvedMethod selected = null;
        boolean hasDeclarations = false;
        for (var declaration : declarations.entrySet()) {
            var overloads = declaration.getValue();
            if (overloads.isEmpty()) {
                throw new PendingTypeException(name);
            }
            for (MethodInfo signature : overloads) {
                if (signature.isStatic() != method.methodInfo().isStatic()) {
                    continue;
                }
                hasDeclarations = true;
                if (getPhase(signature, args) == PHASE_NONE) {
                    continue;
                }
                ArgumentMatch match = matchArguments(declaration.getKey(), signature, args);
                if (match == ArgumentMatch.NONE) {
                    continue;
                }
                dynamic |= match == ArgumentMatch.DYNAMIC;
                if (dynamic && selected != null) {
                    return method;
                }
                if (selected == null || match == ArgumentMatch.EXACT) {
                    selected = new ResolvedMethod(method.owner(), method.methodInfo(), method.isInterface(), signature);
                }
                if (!dynamic && match == ArgumentMatch.EXACT) {
                    return selected;
                }
            }
        }
        if (selected != null) {
            return selected;
        }
        if (hasDeclarations) {
            throw getException(ast, "No overload of " + name + " accepts these arguments");
        }
        return method;
    }

    /** Prefer a declaration that has the same optional members and record keys, and
     * avoid unboxing a possibly null argument when a boxed overload is available. */
    private boolean needsFallback(Argument arg, GenericTypeInfo.ElementType parameter)
            throws Swc4jByteCodeCompilerException {
        if (arg.isNull() || Argument.TYPE_FUNCTION.equals(arg.type())) {
            return false;
        }
        if (TypeConversionUtils.isPrimitiveType(parameter.type()) && !TypeConversionUtils.isPrimitiveType(arg.type())
                && TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(arg.type()))) {
            return true;
        }
        var optional = compiler.getTypeResolver().getOptionalMembers(parameter);
        if (optional.isEmpty() && !parameter.isKind(GenericTypeInfo.Kind.RECORD)) {
            return false;
        }
        var actual = compiler.getTypeResolver().inferElementType(arg.expr());
        return actual.isKind(GenericTypeInfo.Kind.RECORD) && parameter.isKind(GenericTypeInfo.Kind.RECORD)
                && !Objects.equals(actual.genericTypeInfo().getKeyType(), parameter.genericTypeInfo().getKeyType())
                || !optional.isEmpty() && !compiler.getTypeResolver().getMemberTypes(actual, true).keySet().containsAll(optional);
    }

    /** Unknown nested values can leave several erased overloads applicable. */
    private boolean hasUnknownArgument(GenericTypeInfo.ElementType type, Set<Object> seen) {
        var info = type.genericTypeInfo();
        if (ArithmeticUtils.isUnknown(compiler, type) || info != null && (info.getVariable() != null || info.isNullable())) {
            return true;
        }
        if (ValueConversionUtils.isRecordSource(compiler, type.type())) {
            return seen.add(type.type()) && compiler.getTypeResolver().getMemberTypes(type, true).values().stream()
                    .anyMatch(member -> hasUnknownArgument(member, seen));
        }
        if (info == null || !seen.add(info.getTraversalKey())) {
            return false;
        }
        if (info.getMembers() != null) {
            return info.getMembers().values().stream().anyMatch(member -> hasUnknownArgument(member, seen));
        }
        if (type.isKind(GenericTypeInfo.Kind.FUNCTION)) {
            return hasUnknownArgument(info.getReturnType(), seen);
        }
        return (info.isArray() || info.isRecord() || type.isKind(GenericTypeInfo.Kind.CLASS))
                && info.getElementTypes().stream().anyMatch(element -> hasUnknownArgument(element, seen));
    }

    private enum ArgumentMatch {
        NONE, FALLBACK, EXACT, DYNAMIC
    }

    private ArgumentMatch matchArguments(Swc4jAstFunction declaration, MethodInfo signature, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        ArgumentMatch match = ArgumentMatch.EXACT;
        List<String> types = ScoreUtils.parseParameterDescriptors(signature.descriptor());
        for (int i = 0; i < args.size() && (i < types.size() || signature.isVarArgs()); i++) {
            int index = Math.min(i, types.size() - 1);
            GenericTypeInfo info = signature.signature().getParameterTypeInfo(index);
            Argument arg = args.get(i);
            if (arg.expr() == null) {
                continue;
            }
            if (signature.isVarArgs() && i >= types.size() - 1) {
                if (info != null && info.getElementType() != null
                        && !LiteralTypeUtils.isFitting(compiler, arg.expr(), info.getElementType())) {
                    return ArgumentMatch.NONE;
                }
                continue;
            }
            // The JVM descriptor alone cannot distinguish null, object and any.
            var annotation = compiler.getTypeResolver().getTypeAnn(declaration == null ? null : declaration.getParams().get(i).getPat());
            if (declaration != null && arg.isNull() && !compiler.getTypeResolver().acceptsNullish(
                    annotation, Argument.TYPE_UNDEFINED.equals(arg.type()))
                    && (info == null || !info.isNullable())) {
                return ArgumentMatch.NONE;
            }
            if (annotation.isPresent() && annotation.get().getTypeAnn() instanceof Swc4jAstTsKeywordType keyword
                    && keyword.getKind() == Swc4jAstTsKeywordTypeKind.TsObjectKeyword
                    && (ConstantJavaType.LJAVA_LANG_STRING.equals(arg.type())
                    || ConstantJavaType.LJAVA_MATH_BIGINTEGER.equals(arg.type())
                    || TypeConversionUtils.isPrimitiveType(TypeConversionUtils.getPrimitiveType(arg.type())))) {
                return ArgumentMatch.NONE;
            }
            var parameter = new GenericTypeInfo.ElementType(types.get(i), info);
            if (match == ArgumentMatch.EXACT && needsFallback(arg, parameter)) {
                match = ArgumentMatch.FALLBACK;
            }
            if (info == null) {
                if (!arg.isNull() && !Argument.TYPE_FUNCTION.equals(arg.type())) {
                    var actual = compiler.getTypeResolver().inferElementType(arg.expr());
                    if ((actual.isKind(GenericTypeInfo.Kind.UNION) || actual.isKind(GenericTypeInfo.Kind.INTERSECTION)
                            || actual.genericTypeInfo() != null && (actual.genericTypeInfo().getMembers() != null
                            || actual.genericTypeInfo().isRecord()))
                            && !LiteralTypeUtils.isFittingType(compiler, actual, parameter)) {
                        return ArgumentMatch.NONE;
                    }
                }
                continue;
            }
            if (info.getKind() == GenericTypeInfo.Kind.FUNCTION) {
                if (!Argument.TYPE_FUNCTION.equals(arg.type()) && !arg.isNull()) {
                    var actual = compiler.getTypeResolver().inferElementType(arg.expr());
                    if (actual.genericTypeInfo() != null && actual.genericTypeInfo().getMembers() != null) {
                        return ArgumentMatch.NONE;
                    }
                }
                GenericTypeInfo.ElementType result;
                try {
                    result = compiler.getArrowExpressionProcessor().inferReturnType(arg.expr(), parameter);
                } catch (Swc4jByteCodeCompilerException mismatch) {
                    // A callback annotation or its body may only fit a later contextual signature.
                    return ArgumentMatch.NONE;
                }
                if (result != null && hasUnknownArgument(result, new HashSet<>())) {
                    match = ArgumentMatch.DYNAMIC;
                }
                if (result != null && !ConstantJavaType.ABBR_VOID.equals(info.getReturnType().type())
                        && !LiteralTypeUtils.isFittingType(compiler, result, info.getReturnType())) {
                    return ArgumentMatch.NONE;
                }
                continue;
            }
            if (parameter.equals(GenericTypeInfo.ElementType.NULL_RESULT) ? !arg.isNull()
                    : !LiteralTypeUtils.isFitting(compiler, arg.expr(), parameter)) {
                return ArgumentMatch.NONE;
            }
        }
        return match;
    }

    private ResolvedProperty findProperty(String owner, String name, Set<String> visited) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (!visited.add(owner) || typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
            return null;
        }
        ResolvedProperty property = null;
        PropertyInfo propertyInfo = typeInfo.getProperty(name);
        if (propertyInfo != null) {
            property = new ResolvedProperty(owner, propertyInfo, typeInfo.isInterface());
            if (propertyInfo.getter() != null && propertyInfo.setter() != null) {
                return property;
            }
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            ResolvedProperty parentProperty = findProperty(parentTypeInfo.getInternalName(), name, visited);
            if (property == null) {
                property = parentProperty;
            } else if (parentProperty != null && parentProperty.isInterface() == property.isInterface()) {
                // A class can override only one of the two accessors. The method is inherited.
                property = new ResolvedProperty(owner,
                        property.propertyInfo().merge(parentProperty.propertyInfo()), property.isInterface());
            }
        }
        return property;
    }

    /**
     * Find a property with accessors in a class and its supertypes.
     *
     * @param owner the internal name of the class
     * @param name  the name of the property
     * @return the property or null if there is none
     */
    public ResolvedProperty findProperty(String owner, String name) {
        return findProperty(owner, name, new HashSet<>());
    }

    /**
     * Get the types of the elements of a value whose type is a Java class, such as {@code List<string>} or
     * {@code HashMap<string, number>}.
     *
     * @param type the type
     * @return the same information as for an array or a record, null if the elements have no known type, or the
     * information of the type itself if it is no Java class with elements
     */
    public GenericTypeInfo getCollectionTypeInfo(GenericTypeInfo.ElementType type) {
        if (ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY.equals(type.type())) {
            return GenericTypeInfo.ofArray(new GenericTypeInfo.ElementType(ConstantJavaType.LJAVA_LANG_STRING, null));
        }
        boolean isMap = type.isKind(GenericTypeInfo.Kind.CLASS)
                && ClassHierarchyUtils.isAssignable(compiler, type.type(), ConstantJavaType.LJAVA_UTIL_MAP);
        if (!isMap && !(type.isKind(GenericTypeInfo.Kind.CLASS)
                && ClassHierarchyUtils.isAssignable(compiler, type.type(), "Ljava/lang/Iterable;"))) {
            return type.genericTypeInfo();
        }
        Class<?> collectionClass = isMap ? Map.class : Iterable.class;
        Map<Object, GenericTypeInfo.ElementType> typeArguments =
                getTypeArguments(type, collectionClass.getName().replace('.', '/'));
        List<GenericTypeInfo.ElementType> types = Arrays.stream(collectionClass.getTypeParameters())
                .map(typeParam -> typeArguments.getOrDefault(typeParam, GenericTypeInfo.ElementType.OBJECT)).toList();
        return ArithmeticUtils.isUnknown(compiler, types.get(0)) ? null
                : isMap ? GenericTypeInfo.ofRecord(types.get(0).type(), types.get(1))
                : GenericTypeInfo.ofArray(types.get(0));
    }

    /**
     * Get the constructors of a class.
     *
     * @param owner the internal name of the class
     * @return the constructors
     */
    public List<MethodInfo> getConstructors(String owner) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            if (typeInfo.isPendingMethod(ConstantJavaMethod.METHOD_INIT)) {
                throw new PendingTypeException(ConstantJavaMethod.METHOD_INIT);
            }
            return typeInfo.getMethodOverloads(ConstantJavaMethod.METHOD_INIT);
        }
        List<MethodInfo> constructors = new ArrayList<>();
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
        if (clazz != null) {
            for (Constructor<?> constructor : clazz.getDeclaredConstructors()) {
                int modifiers = constructor.getModifiers();
                if (Modifier.isPublic(modifiers) || Modifier.isProtected(modifiers)) {
                    constructors.add(new MethodInfo(
                            ConstantJavaMethod.METHOD_INIT,
                            getParameterDescriptor(constructor.getParameterTypes()) + ConstantJavaType.ABBR_VOID,
                            ConstantJavaType.ABBR_VOID,
                            false,
                            constructor.isVarArgs(),
                            false,
                            Modifier.isPublic(modifiers) ? MemberAccess.PUBLIC : MemberAccess.PROTECTED,
                            JavaGenericsUtils.getSignature(constructor)));
                }
            }
        }
        return constructors;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get all methods with a name in a class, its superclasses and its interfaces. Overridden methods are not
     * included.
     *
     * @param owner the internal name of the class
     * @param name  the name of the method
     * @return the methods
     */
    public List<ResolvedMethod> getMethods(String owner, String name) {
        List<ResolvedMethod> methods = new ArrayList<>();
        collectMethods(owner, name, methods, new HashSet<>());
        return methods;
    }

    /**
     * Get all methods of a class with a name in the class file, which also finds the accessors of properties.
     *
     * @param owner   the internal name of the class
     * @param jvmName the name in the class file
     * @return the methods
     */
    public List<ResolvedMethod> getMethodsByJvmName(String owner, String jvmName) {
        List<ResolvedMethod> methods = new ArrayList<>();
        Deque<String> pendingTypes = new ArrayDeque<>(List.of(owner));
        Set<String> visitedTypes = new HashSet<>();
        while (!pendingTypes.isEmpty()) {
            String internalName = pendingTypes.remove();
            JavaTypeInfo typeInfo =
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
            if (visitedTypes.add(internalName) && typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
                typeInfo.getMethods().values().stream().flatMap(List::stream)
                        .filter(methodInfo -> methodInfo.methodName().equals(jvmName))
                        .forEach(methodInfo -> methods.add(
                                new ResolvedMethod(internalName, methodInfo, typeInfo.isInterface())));
                pendingTypes.addAll(ClassHierarchyUtils.getSuperTypes(compiler, internalName));
            }
        }
        return methods;
    }

    /**
     * Get the method that is more specific than all others.
     *
     * @return the method or null if there is none
     */
    private ResolvedMethod getMostSpecificMethod(List<ResolvedMethod> methods, int argCount) {
        for (ResolvedMethod method : methods) {
            List<String> paramTypes = getParameterTypes(method.methodInfo(), argCount);
            boolean isMostSpecific = true;
            for (ResolvedMethod otherMethod : methods) {
                List<String> otherParamTypes = getParameterTypes(otherMethod.methodInfo(), argCount);
                for (int i = 0; i < argCount && isMostSpecific; i++) {
                    isMostSpecific = getTypePhase(paramTypes.get(i), otherParamTypes.get(i)) == PHASE_STRICT;
                }
            }
            if (isMostSpecific) {
                return method;
            }
        }
        return null;
    }

    /**
     * Get the type of the parameter for each argument. The parameter for the variable arguments is repeated if the
     * arguments are not passed as an array.
     */
    private List<String> getParameterTypes(MethodInfo methodInfo, int argCount) {
        List<String> paramTypes = new ArrayList<>(ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()));
        if (methodInfo.isVarArgs() && paramTypes.size() != argCount) {
            String elementType = TypeConversionUtils.getArrayElementType(paramTypes.remove(paramTypes.size() - 1));
            while (paramTypes.size() < argCount) {
                paramTypes.add(elementType);
            }
        }
        return paramTypes;
    }

    private int getPhase(Argument arg, String paramType) throws Swc4jByteCodeCompilerException {
        if (arg.isNull()) {
            return TypeConversionUtils.isPrimitiveType(paramType) ? PHASE_NONE : PHASE_STRICT;
        }
        if (Argument.TYPE_FUNCTION.equals(arg.type())) {
            FunctionTypeResolver functionTypeResolver = compiler.getFunctionTypeResolver();
            List<String> functionParamTypes = compiler.getMemory().getScopedFunctionalInterfaceRegistry()
                    .getParamTypes(paramType);
            if (functionParamTypes == null) {
                return ConstantJavaType.LJAVA_LANG_OBJECT.equals(paramType) ? PHASE_LOOSE : PHASE_NONE;
            }
            if (!functionTypeResolver.isFunctionConvertible(arg.expr(), paramType)) {
                return PHASE_NONE;
            }
            // The count of the parameters selects between overloads such as Runnable and Consumer
            int paramCount = functionTypeResolver.getParameterCount(arg.expr());
            return functionParamTypes.size() == paramCount ? PHASE_STRICT
                    : functionParamTypes.size() > paramCount ? PHASE_LOOSE : PHASE_CAST;
        }
        if (arg.expr() != null && ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(paramType)) {
            var source = compiler.getTypeResolver().inferElementType(arg.expr());
            if (source.isKind(GenericTypeInfo.Kind.INTERSECTION)
                    && source.genericTypeInfo().getElementTypes().stream().anyMatch(part -> part.isKind(GenericTypeInfo.Kind.RECORD))) {
                return PHASE_STRICT;
            }
        }
        int phase = getTypePhase(arg.type(), paramType);
        if (phase != PHASE_NONE && phase != PHASE_CAST) {
            return phase;
        }
        if (ConstantJavaType.ABBR_INTEGER.equals(ValueConversionUtils.getEnumValueType(compiler, paramType))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(arg.type()))) {
            // A number stands for the member of an enum that has the value
            return PHASE_LITERAL;
        }
        return LiteralUtils.isConvertible(compiler, arg.expr(), paramType)
                || phase == PHASE_NONE && isFitting(arg, paramType) ? PHASE_LITERAL : phase;
    }

    private int getPhase(MethodInfo methodInfo, List<Argument> args, List<String> paramTypes)
            throws Swc4jByteCodeCompilerException {
        int phase = PHASE_STRICT;
        for (int i = 0; i < paramTypes.size(); i++) {
            int argPhase = Argument.TYPE_UNDEFINED.equals(args.get(i).type())
                    && methodInfo.signature().defaultParameters().contains(i)
                    ? PHASE_STRICT : getPhase(args.get(i), paramTypes.get(i));
            if (argPhase == PHASE_NONE) {
                return PHASE_NONE;
            }
            phase = Math.max(phase, argPhase);
        }
        return phase;
    }

    private int getPhase(MethodInfo methodInfo, List<Argument> args) throws Swc4jByteCodeCompilerException {
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        if (isSelectedByUndefined(methodInfo, paramTypes, args)) {
            return getPhase(methodInfo, args, paramTypes);
        }
        if (args.size() == paramTypes.size()) {
            int phase = getPhase(methodInfo, args, paramTypes);
            if (phase != PHASE_NONE && !(methodInfo.isVarArgs() && phase == PHASE_CAST)) {
                return phase;
            }
        }
        if (!methodInfo.isVarArgs() || args.size() < paramTypes.size() - 1) {
            return PHASE_NONE;
        }
        String elementType = TypeConversionUtils.getArrayElementType(paramTypes.remove(paramTypes.size() - 1));
        while (paramTypes.size() < args.size()) {
            paramTypes.add(elementType);
        }
        int phase = getPhase(methodInfo, args, paramTypes);
        return phase == PHASE_NONE ? phase : phase <= PHASE_LOOSE ? PHASE_VAR_ARGS : PHASE_VAR_ARGS_CAST;
    }

    /**
     * Get the types that replace the type parameters of a class for a receiver.
     *
     * @param receiverType the type of the receiver
     * @param owner        the internal name of the class of the receiver or of one of its supertypes
     * @return the types by type parameter
     */
    public Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            GenericTypeInfo.ElementType receiverType, String owner) {
        List<GenericTypeInfo.ElementType> typeArguments = !receiverType.isKind(GenericTypeInfo.Kind.CLASS)
                ? List.of() : receiverType.genericTypeInfo().getElementTypes();
        Map<Object, GenericTypeInfo.ElementType> result = !TypeConversionUtils.isObjectDescriptor(receiverType.type()) ? null
                : getTypeArguments(TypeConversionUtils.descriptorToInternalName(receiverType.type()),
                typeArguments, owner, new HashSet<>());
        return result == null ? Map.of() : result;
    }

    /**
     * Include the type variables of the superclass that declared an inherited constructor.
     *
     * @param type the constructed type
     * @param owner the internal class name
     * @return the substitutions for the constructor
     */
    public Map<Object, GenericTypeInfo.ElementType> getConstructorTypeArguments(
            GenericTypeInfo.ElementType type, String owner) {
        Map<Object, GenericTypeInfo.ElementType> arguments = new HashMap<>(getTypeArguments(type, owner));
        JavaTypeInfo info = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        while (info != null && info.isDeclaredInTypeScript() && !info.isInterface()) {
            owner = ClassHierarchyUtils.getSuperClass(compiler, owner);
            if (owner == null) {
                break;
            }
            arguments.putAll(getTypeArguments(type, owner));
            info = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(owner);
        }
        return arguments;
    }

    private Map<Object, GenericTypeInfo.ElementType> getTypeArguments(
            String internalName, List<GenericTypeInfo.ElementType> typeArguments, String owner, Set<String> visited) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (!visited.add(internalName)) {
            return null;
        }
        if (typeInfo == null || !typeInfo.isDeclaredInTypeScript()) {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
            Class<?> ownerClass = compiler.getMemory().getClassResolver().resolveOrNull(owner.replace('/', '.'));
            return clazz == null || ownerClass == null || !ownerClass.isAssignableFrom(clazz)
                    ? null : JavaGenericsUtils.getTypeArguments(clazz, typeArguments);
        }
        Map<Object, GenericTypeInfo.ElementType> result = new HashMap<>();
        for (int i = 0; i < Math.min(typeArguments.size(), typeInfo.getTypeParams().size()); i++) {
            // A type argument void stands for a missing value
            GenericTypeInfo.ElementType typeArgument = typeArguments.get(i);
            Swc4jAstTsTypeParam typeParam = typeInfo.getTypeParams().get(i);
            boolean isKnown = typeArgument.genericTypeInfo() == null
                    || typeArgument.genericTypeInfo().getVariable() != typeParam;
            if (isKnown) {
                result.put(typeParam, ConstantJavaType.ABBR_VOID.equals(typeArgument.type())
                        ? GenericTypeInfo.ElementType.OBJECT : typeArgument);
            }
        }
        if (internalName.equals(owner)) {
            return result;
        }
        for (JavaTypeInfo parentTypeInfo : typeInfo.getParentTypeInfos()) {
            Map<Object, GenericTypeInfo.ElementType> parentResult = getTypeArguments(parentTypeInfo.getInternalName(),
                    typeInfo.getParentTypeArguments(parentTypeInfo.getInternalName()).stream()
                            .map(typeArgument -> typeArgument.substitute(result)).toList(), owner, visited);
            if (parentResult != null) {
                return parentResult;
            }
        }
        return null;
    }

    /**
     * Get the type parameters of a class.
     *
     * @param internalName the internal name of the class
     * @return the type parameters, which are type variables for a Java class
     */
    public List<?> getTypeParameters(String internalName) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            return typeInfo.getTypeParams();
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        return clazz == null ? List.of() : List.of(clazz.getTypeParameters());
    }

    private int getTypePhase(String argType, String paramType) {
        if (argType.equals(paramType)) {
            return PHASE_STRICT;
        }
        boolean isPrimitiveArgument = TypeConversionUtils.isPrimitiveType(argType);
        boolean isPrimitiveParameter = TypeConversionUtils.isPrimitiveType(paramType);
        String enumValueType = ValueConversionUtils.getEnumValueType(compiler, argType);
        if (enumValueType != null && (ConstantJavaType.LJAVA_LANG_STRING.equals(paramType)
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(paramType)))) {
            // A member of an enum can be passed as its value
            return getTypePhase(enumValueType, paramType) == PHASE_NONE ? PHASE_NONE : PHASE_LOOSE;
        }
        if (isPrimitiveArgument && isPrimitiveParameter) {
            return isWidening(argType, paramType) ? PHASE_STRICT : PHASE_NONE;
        }
        if (!isPrimitiveParameter) {
            String from = TypeConversionUtils.getPrimitiveType(argType);
            String to = TypeConversionUtils.getPrimitiveType(paramType);
            if (!from.equals(to) && TypeConversionUtils.isNumericPrimitive(from)
                    && TypeConversionUtils.isNumericPrimitive(to) && isWidening(from, to)) {
                // Prefer exact boxing and the ordinary Java conversions.
                return PHASE_LITERAL;
            }
        }
        if (isPrimitiveArgument) {
            return !ConstantJavaType.ABBR_VOID.equals(argType) && ClassHierarchyUtils.isAssignable(
                    compiler, TypeConversionUtils.getWrapperType(argType), paramType) ? PHASE_LOOSE : PHASE_NONE;
        }
        if (isPrimitiveParameter) {
            String primitiveType = TypeConversionUtils.getPrimitiveType(argType);
            return TypeConversionUtils.isPrimitiveType(primitiveType) && isWidening(primitiveType, paramType) ? PHASE_LOOSE
                    : ConstantJavaType.LJAVA_LANG_OBJECT.equals(argType) ? PHASE_CAST : PHASE_NONE;
        }
        if (ConstantJavaType.ABBR_VOID.equals(argType)) {
            return PHASE_NONE;
        }
        return ClassHierarchyUtils.isAssignable(compiler, argType, paramType) ? PHASE_STRICT
                : compiler.getFunctionTypeResolver().isAdaptable(argType, paramType) ? PHASE_LOOSE
                : ConstantJavaType.LJAVA_LANG_OBJECT.equals(argType) ? PHASE_CAST : PHASE_NONE;
    }

    /**
     * Check whether a list element can be converted to another numeric type after unboxing.
     *
     * @param source the actual descriptor
     * @param target the expected descriptor
     * @return true if both are numeric and the conversion preserves or widens the primitive type
     */
    public boolean isNumericWidening(String source, String target) {
        String from = TypeConversionUtils.getPrimitiveType(source);
        String to = TypeConversionUtils.getPrimitiveType(target);
        return TypeConversionUtils.isNumericPrimitive(from) && TypeConversionUtils.isNumericPrimitive(to)
                && isConvertible(from, to);
    }

    /**
     * Check if a method can use a value of a type as a parameter of another type, possibly after a cast.
     *
     * @param fromType the type descriptor of the value
     * @param toType   the type descriptor of the parameter
     * @return true if there is a conversion
     */
    public boolean isConvertible(String fromType, String toType) {
        return getTypePhase(fromType, toType) != PHASE_NONE
                || !TypeConversionUtils.isPrimitiveType(fromType) && !TypeConversionUtils.isPrimitiveType(toType)
                && ClassHierarchyUtils.isAssignable(compiler, toType, fromType);
    }

    /**
     * Check if a method can use an argument as a parameter of another type, possibly after a cast or as an object with the
     * same members.
     *
     * @param arg    the argument
     * @param toType the type descriptor of the parameter
     * @return true if there is a conversion
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public boolean isConvertible(Argument arg, String toType) throws Swc4jByteCodeCompilerException {
        return isConvertible(arg.type(), toType) || isFitting(arg, toType);
    }

    /**
     * Can an argument be converted although its class is not related to the type of the parameter: a list to an array, or
     * an object with the members of an interface.
     */
    private boolean isFitting(Argument arg, String paramType) throws Swc4jByteCodeCompilerException {
        if (ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP.equals(paramType)
                && ValueConversionUtils.isRecordSource(compiler, arg.type())) {
            return true;
        }
        if (ValueConversionUtils.isArrayConversion(compiler, arg.type(), paramType)) {
            return true;
        }
        InterfaceAdapterResolver interfaceAdapterResolver = compiler.getInterfaceAdapterResolver();
        if (interfaceAdapterResolver.isObjectInterface(paramType)) {
            return true;
        }
        if (TypeConversionUtils.isPrimitiveType(arg.type())
                || !interfaceAdapterResolver.isAdaptable(arg.type(), paramType)) {
            return false;
        }
        if (arg.expr() != null) {
            var value = compiler.getTypeResolver().inferElementType(arg.expr());
            if (value.isKind(GenericTypeInfo.Kind.INTERSECTION)) {
                return interfaceAdapterResolver.findMissingMember(
                        compiler.getTypeResolver().toVisibleType(value).genericTypeInfo(), paramType) == null;
            }
        }
        boolean isMap = ClassHierarchyUtils.isAssignable(compiler, arg.type(), ConstantJavaType.LJAVA_UTIL_MAP);
        return isMap ? arg.expr() == null || interfaceAdapterResolver.findMissingMember(
                compiler.getTypeResolver().inferGenericTypeInfo(arg.expr()), paramType) == null
                : interfaceAdapterResolver.findMissingMember(arg.type(), paramType) == null;
    }

    private boolean isMoreSpecific(String type, String otherType) {
        return !type.equals(otherType) && ClassHierarchyUtils.isAssignable(compiler, type, otherType);
    }

    /**
     * Check if a call passes {@code undefined} for all parameters that an overload for omitted parameters does not
     * have.
     */
    private boolean isSelectedByUndefined(MethodInfo methodInfo, List<String> paramTypes, List<Argument> args) {
        return methodInfo.isDefaultOverload() && args.size() > paramTypes.size()
                && args.subList(paramTypes.size(), args.size()).stream()
                .allMatch(arg -> Argument.TYPE_UNDEFINED.equals(arg.type()));
    }

    /**
     * Does a call pass undefined for a parameter with a default value and omit later arguments. Only the method with all
     * parameters can calculate both default values.
     */
    private boolean isUndefinedBeforeOmitted(ResolvedMethod method, List<ResolvedMethod> methods, List<Argument> args) {
        MethodInfo methodInfo = method.methodInfo();
        return methodInfo.signature().defaultParameters().stream().anyMatch(
                index -> index < args.size() && Argument.TYPE_UNDEFINED.equals(args.get(index).type()))
                && methods.stream().anyMatch(otherMethod -> otherMethod.owner().equals(method.owner())
                && methodInfo.descriptor().equals(otherMethod.methodInfo().signature().fullDescriptor())
                && ScoreUtils.parseParameterDescriptors(otherMethod.methodInfo().descriptor()).size() == args.size());
    }

    private ResolvedMethod select(
            ISwc4jAst ast,
            List<ResolvedMethod> methods,
            String name,
            List<Argument> args,
            String receiverType) throws Swc4jByteCodeCompilerException {
        List<ResolvedMethod> candidates = new ArrayList<>();
        int bestPhase = Integer.MAX_VALUE;
        ResolvedMethod inaccessibleMethod = null;
        for (ResolvedMethod method : methods) {
            int phase = getPhase(method.methodInfo(), isUndefinedBeforeOmitted(method, methods, args)
                    ? CallUtils.addOmittedArguments(args, method.methodInfo(),
                    ScoreUtils.parseParameterDescriptors(method.methodInfo().descriptor()).size()) : args);
            if (phase == PHASE_NONE) {
                continue;
            }
            if (!canAccess(method.methodInfo().access(), method.owner(), receiverType)) {
                inaccessibleMethod = method;
            } else if (phase <= bestPhase) {
                if (phase < bestPhase) {
                    candidates.clear();
                    bestPhase = phase;
                }
                candidates.add(method);
            }
        }
        if (candidates.isEmpty()) {
            if (inaccessibleMethod != null) {
                checkAccess(ast, inaccessibleMethod.methodInfo().access(), inaccessibleMethod.owner(), name, receiverType);
            }
            return null;
        }
        Optional<ResolvedMethod> defaultOverload = candidates.stream().filter(method -> isSelectedByUndefined(
                method.methodInfo(), ScoreUtils.parseParameterDescriptors(method.methodInfo().descriptor()), args)).findFirst();
        if (defaultOverload.isPresent()) {
            return defaultOverload.get();
        }
        ResolvedMethod method = candidates.get(0);
        if (candidates.size() > 1) {
            if (bestPhase == PHASE_CAST || bestPhase == PHASE_VAR_ARGS_CAST) {
                method = selectErased(ast, candidates, name, args);
            } else {
                ResolvedMethod mostSpecificMethod = getMostSpecificMethod(candidates, args.size());
                method = mostSpecificMethod == null ? method : mostSpecificMethod;
            }
        }
        return method;
    }

    /**
     * Select an overload for arguments whose types are not known. The type of the value would decide, but a cast
     * selects the overload during the compilation. If the overloads differ in numeric types only, the widest type
     * keeps the value.
     */
    private ResolvedMethod selectErased(
            ISwc4jAst ast, List<ResolvedMethod> methods, String name, List<Argument> args)
            throws Swc4jByteCodeCompilerException {
        List<ResolvedMethod> candidates = new ArrayList<>(methods);
        for (int i = 0; i < args.size(); i++) {
            if (!ConstantJavaType.LJAVA_LANG_OBJECT.equals(args.get(i).type())) {
                continue;
            }
            int index = i;
            List<String> paramTypes = candidates.stream().map(
                    method -> getParameterTypes(method.methodInfo(), args.size()).get(index)).toList();
            if (paramTypes.stream().distinct().count() == 1) {
                continue;
            }
            int widestType = paramTypes.stream().mapToInt(
                    type -> NUMERIC_TYPES.indexOf(TypeConversionUtils.getPrimitiveType(type))).max().orElse(-1);
            if (paramTypes.stream().anyMatch(type -> !TypeConversionUtils.isNumericPrimitive(
                    TypeConversionUtils.getPrimitiveType(type)))) {
                String displayName = ConstantJavaMethod.METHOD_INIT.equals(name)
                        ? methods.get(0).owner().replace('/', '.') : name;
                throw getException(ast, "The call of " + displayName + " is ambiguous, because the type of argument "
                        + (i + 1) + " is not known. Cast it to " + String.join(" or ", paramTypes.stream()
                        .map(TypeConversionUtils::descriptorToTypeName).distinct().toList()));
            }
            candidates.removeIf(method -> NUMERIC_TYPES.indexOf(TypeConversionUtils.getPrimitiveType(
                    getParameterTypes(method.methodInfo(), args.size()).get(index))) != widestType);
        }
        ResolvedMethod mostSpecificMethod = getMostSpecificMethod(candidates, args.size());
        return mostSpecificMethod == null ? candidates.get(0) : mostSpecificMethod;
    }

    /**
     * A field and the class that declares it.
     *
     * @param owner     the internal name of the class that declares the field
     * @param fieldInfo the field
     */
    public record ResolvedField(String owner, FieldInfo fieldInfo) {
        /**
         * Get the field that exists in the class file, which is a field of a superclass if this one declares it again.
         *
         * @return the field
         */
        public ResolvedField getStoredField() {
            return fieldInfo.inheritedField() == null ? this : fieldInfo.inheritedField().getStoredField();
        }
    }

    /**
     * A method and the class that a call has to name.
     *
     * @param owner       the internal name of the class that has the method
     * @param methodInfo  the method
     * @param isInterface true if the owner is an interface
     * @param declaration the signature visible to the caller
     */
    public record ResolvedMethod(String owner, MethodInfo methodInfo, boolean isInterface, MethodInfo declaration) {
        /**
         * Resolve a method that supplies its own call signature.
         *
         * @param owner the declaring class
         * @param methodInfo the implementation
         * @param isInterface true for an interface invocation
         */
        public ResolvedMethod(String owner, MethodInfo methodInfo, boolean isInterface) {
            this(owner, methodInfo, isInterface, methodInfo);
        }
    }

    /**
     * A property with accessors and the class or the interface that declares it.
     *
     * @param owner        the internal name of the class or the interface
     * @param propertyInfo the property
     * @param isInterface  true if the owner is an interface
     */
    public record ResolvedProperty(String owner, PropertyInfo propertyInfo, boolean isInterface) {
    }
}
