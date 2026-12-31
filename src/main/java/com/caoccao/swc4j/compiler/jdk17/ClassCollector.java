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

import com.caoccao.swc4j.ast.clazz.*;
import com.caoccao.swc4j.ast.enums.Swc4jAstMethodKind;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.ast.stmt.*;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsIndexSignature;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsThisType;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParamInstantiation;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.HeritageUtils;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Collects the superclasses, the fields, the constructors and the methods of all classes, and the functions and
 * the variables of the namespaces.
 * <p>
 * The declarations are complete before any code is generated. The members are collected in an order that lets the type
 * of an initializer or of an inferred result use the declarations it needs: superclasses, fields, constructors,
 * methods and variables with a type annotation, and finally those without one.
 */
public final class ClassCollector {
    private static final int MAX_INFERENCE_PASSES = 8;
    /**
     * The collected signatures of each method, which are replaced if the type of the result changes.
     */
    private final Map<ClassMethodInfo, List<MethodInfo>> collectedMethodInfos = new IdentityHashMap<>();
    private final AccessorNameResolver accessorNameResolver;
    private final ByteCodeCompiler compiler;
    /**
     * The number of declared overloads by class and method. They precede the overloads for default arguments, so
     * that a declared method wins.
     */
    private final Map<String, Integer> declaredCounts = new HashMap<>();
    private final Map<Swc4jAstFunction, ReturnTypeInfo> returnTypes = new IdentityHashMap<>();

    /**
     * Instantiates a new class collector.
     *
     * @param compiler the compiler
     */
    public ClassCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
        accessorNameResolver = new AccessorNameResolver(compiler);
    }

    private static void collectReturnStmts(ISwc4jAst ast, List<Swc4jAstReturnStmt> returnStmts) {
        if (ast instanceof Swc4jAstReturnStmt returnStmt) {
            returnStmts.add(returnStmt);
        } else if (!(ast instanceof ISwc4jAstExpr) && !(ast instanceof ISwc4jAstDecl)) {
            // Expressions and declarations contain the return statements of other functions only
            ast.getChildNodes().forEach(child -> collectReturnStmts(child, returnStmts));
        }
    }

    /**
     * Get the name of a private member in the class file. It is the name without the leading #, unless the class has a
     * public member with that name.
     */
    private static String getJvmName(String name, Set<String> publicNames) {
        return JvmNameUtils.encode(publicNames.contains(name) ? MemberResolver.getPrivateName(name) : name);
    }

    private static Set<String> getMethodNames(Swc4jAstClass clazz) {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstClassMethod classMethod) {
                names.add(AstUtils.extractPropertyName(classMethod.getKey()));
            }
        }
        return names;
    }

    /**
     * Get the name of a private method in the class file.
     *
     * @param clazz the class
     * @param name  the name without the leading #
     * @return the method name
     */
    public static String getPrivateMethodName(Swc4jAstClass clazz, String name) {
        return getJvmName(name, getMethodNames(clazz));
    }

    /**
     * Check if a method returns its receiver, so that the type of a call is the type of the receiver.
     */
    private static boolean isReturningThis(Swc4jAstFunction function) {
        if (function.getReturnType().isPresent()) {
            return function.getReturnType().get().getTypeAnn() instanceof Swc4jAstTsThisType;
        }
        List<Swc4jAstReturnStmt> returnStmts = new ArrayList<>();
        function.getBody().ifPresent(body -> collectReturnStmts(body, returnStmts));
        return !returnStmts.isEmpty() && returnStmts.stream().allMatch(returnStmt -> returnStmt.getArg()
                .map(AstUtils::stripParentheses).orElse(null) instanceof Swc4jAstThisExpr);
    }

    private void addField(
            ClassInfo classInfo,
            List<PendingMember> pendingMembers,
            ISwc4jAst declaration,
            String name,
            String jvmName,
            Optional<Swc4jAstTsTypeAnn> typeAnn,
            Optional<ISwc4jAstExpr> initializer,
            boolean isStatic,
            boolean isOptional,
            MemberAccess access,
            boolean isReadonly) throws Swc4jByteCodeCompilerException {
        GenericTypeInfo.ElementType type;
        boolean deferred = false;
        try {
            type = compiler.getTypeResolver().toValueType(typeAnn);
            type = isOptional ? compiler.getTypeResolver().toOptionalType(type) : type;
        } catch (PendingTypeException e) {
            type = GenericTypeInfo.ElementType.OBJECT;
            deferred = true;
        }
        // The type of an initializer can depend on methods that are collected later
        boolean isInferred = typeAnn.isEmpty() && initializer.isPresent();
        MemberResolver.ResolvedField inheritedField = isStatic || access == MemberAccess.PRIVATE
                ? null : findDeclaredField(classInfo.typeInfo, name);
        boolean isPending = deferred || isInferred || inheritedField != null && inheritedField.fieldInfo().descriptor() == null;
        String declaredDescriptor = type.type();
        String descriptor = isPending ? null : declaredDescriptor;
        FieldInfo fieldInfo = new FieldInfo(jvmName, descriptor, isStatic, initializer, access, isReadonly,
                type.genericTypeInfo(), isInferred && !isReadonly ? declaration : null,
                isStatic || isPending || access == MemberAccess.PRIVATE ? null
                        : findInheritedField(declaration, classInfo.typeInfo, name, descriptor));
        classInfo.typeInfo.addField(name, fieldInfo);
        if (isPending) {
            pendingMembers.add(new ClassFieldInfo(classInfo, name, declaration, fieldInfo, typeAnn, isOptional));
        }
    }

    private void checkAccessorParameters(ISwc4jAst ast, ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        List<Swc4jAstParam> params = method.function.getParams();
        if (method.kind == Swc4jAstMethodKind.Getter && !params.isEmpty()) {
            throw getException(ast, "The getter " + method.name + " cannot have parameters");
        }
        if (method.kind == Swc4jAstMethodKind.Setter
                && (params.size() != 1 || params.get(0).getPat() instanceof Swc4jAstRestPat)) {
            throw getException(ast, "The setter " + method.name + " needs exactly one parameter");
        }
    }

    private void checkDuplicateField(ISwc4jAst ast, JavaTypeInfo typeInfo, String name)
            throws Swc4jByteCodeCompilerException {
        if (typeInfo.getField(name) != null || typeInfo.getProperty(name) != null) {
            throw getException(ast, "Duplicate field " + name + " in " + typeInfo.getAlias());
        }
    }

    /**
     * Check that a method does not have the name of a field. An accessor cannot override a field either, because the
     * field of the instance hides it.
     */
    private void checkDuplicateMember(ISwc4jAst ast, ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = method.classInfo.typeInfo;
        FieldInfo fieldInfo = typeInfo.getField(method.name);
        if (fieldInfo != null && fieldInfo.isStatic() == method.isStatic) {
            throw getException(ast, "Duplicate member " + method.name + " in " + typeInfo.getAlias()
                    + ": a field and a method have the same name");
        }
        MemberResolver.ResolvedField field = method.isStatic || method.access == MemberAccess.PRIVATE
                || fieldInfo != null ? null : findDeclaredField(typeInfo, method.name);
        if (field != null) {
            throw getException(ast, "The field " + method.name + " of " + field.owner().replace('/', '.')
                    + " cannot be overridden by a method or an accessor in " + typeInfo.getAlias()
                    + ", because every instance has the field");
        }
    }

    /**
     * Collect the members of all classes, functions and variables of the program.
     *
     * @param declarations the declarations
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved or a class is not valid
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        InterfaceAdapterResolver adapters = compiler.getInterfaceAdapterResolver();
        adapters.beginCollection();
        boolean complete = false;
        try {
            collectDeclarations(declarations);
            complete = true;
        } finally {
            adapters.endCollection(complete);
        }
    }

    private void collectDeclarations(List<DeclarationCollector.Declaration> declarations)
            throws Swc4jByteCodeCompilerException {
        accessorNameResolver.clear();
        returnTypes.clear();
        collectedMethodInfos.clear();
        declaredCounts.clear();
        var registry = compiler.getMemory().getScopedJavaTypeRegistry();
        List<ClassInfo> classInfos = new ArrayList<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstClassDecl classDecl) {
                String internalName = declaration.getQualifiedName(classDecl.getIdent().getSym()).replace('.', '/');
                classInfos.add(new ClassInfo(classDecl.getClazz(), declaration.packageName(),
                        registry.resolveByInternalName(internalName), null));
            }
        }
        List<PendingMember> pendingMembers = new ArrayList<>();
        var functionRegistry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        for (String packageName : functionRegistry.getPackages()) {
            String className = functionRegistry.getDummyClassName(packageName);
            String internalName = packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            ClassInfo classInfo =
                    new ClassInfo(null, packageName, registry.resolveByInternalName(internalName), null);
            for (Swc4jAstVarDecl varDecl : functionRegistry.getVariables(packageName)) {
                for (Swc4jAstVarDeclarator declarator : varDecl.getDecls()) {
                    pendingMembers.add(new VariableInfo(classInfo, varDecl, declarator));
                }
            }
            for (var declaration : declarations) {
                if (!packageName.equals(declaration.packageName())
                        || !(declaration.decl() instanceof Swc4jAstFnDecl fnDecl) || fnDecl.isDeclare()) {
                    continue;
                }
                String name = fnDecl.getIdent().getSym();
                pendingMembers.add(new ClassMethodInfo(classInfo, fnDecl.getFunction(), name,
                        JvmNameUtils.encode(name), true, false, MemberAccess.PUBLIC, Swc4jAstMethodKind.Method));
            }
        }
        // A module initializer can query a member before even the parent types are known.
        for (ClassInfo info : classInfos) {
            info.typeInfo.setPendingDeclarations(true);
        }
        for (var declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstTsInterfaceDecl iface && !iface.isDeclare()) {
                registry.resolveByInternalName(declaration.getQualifiedName(iface.getId().getSym()).replace('.', '/'))
                        .setPendingDeclarations(true);
            }
        }
        for (PendingMember member : pendingMembers) {
            if (member instanceof ClassMethodInfo method) {
                method.classInfo.typeInfo.getPendingMethods().add(method.name);
            }
        }
        List<PendingMember> variables = new ArrayList<>(pendingMembers.stream()
                .filter(member -> member instanceof VariableInfo).toList());
        Map<PendingMember, Swc4jByteCodeCompilerException> errors = new IdentityHashMap<>();
        while (variables.removeIf(member -> collectPendingMember(member, errors))) {
            // Resolve independent module values, including forward references.
        }
        for (var pending : compiler.getTsInterfaceCollector().collectPendingInterfaces(declarations)) {
            pendingMembers.add(new InterfaceInfo(new ClassInfo(null, pending.declaration().packageName(),
                    pending.typeInfo(), null), pending));
        }
        collectMembers(classInfos, pendingMembers);
    }

    /**
     * An abstract property has no field. The class reads and writes it by accessors, which the subclasses implement.
     */
    private void collectAbstractProperty(ClassInfo classInfo, Swc4jAstClassProp classProp, String name)
            throws Swc4jByteCodeCompilerException {
        if (!classInfo.clazz.isAbstract()) {
            throw getException(classProp, "Only an abstract class can have the abstract property " + name);
        }
        GenericTypeInfo.ElementType type = compiler.getTypeResolver().toValueType(classProp.getTypeAnn());
        type = classProp.isOptional() ? compiler.getTypeResolver().toOptionalType(type) : type;
        MemberAccess access = MemberAccess.of(classProp.getAccessibility());
        MethodInfo getter = TsInterfaceCollector.ofGetter(name, type, true, access);
        getter = getter.withName(
                accessorNameResolver.getName(classInfo.typeInfo, name, getter.methodName(), true));
        MethodInfo setter = classProp.isReadonly() ? null : TsInterfaceCollector.ofSetter(name, type, true, access);
        setter = setter == null ? null : setter.withName(
                accessorNameResolver.getName(classInfo.typeInfo, name, setter.methodName(), false));
        classInfo.typeInfo.addMethod(getter.methodName(), getter);
        if (setter != null) {
            classInfo.typeInfo.addMethod(setter.methodName(), setter);
        }
        classInfo.typeInfo.addProperty(name, new PropertyInfo(getter, setter));
    }

    /** Retry a declaration in its class context when a type query needs a later declaration. */
    private void deferIfPending(
            ClassInfo owner, List<PendingMember> members, ISwc4jAst ast, List<String> names, Action action)
            throws Swc4jByteCodeCompilerException {
        try {
            action.run();
        } catch (PendingTypeException pending) {
            members.add(new DeferredMember(owner, ast, names, action));
        }
    }

    /** Resolve the fields in the same scope as the signature, including earlier parameters and captures. */
    private void collectParameterProperties(JavaTypeInfo typeInfo, Swc4jAstConstructor constructor)
            throws Swc4jByteCodeCompilerException {
        for (var param : constructor.getParams()) {
            if (param instanceof Swc4jAstTsParamProp property && property.getParam() instanceof ISwc4jAstPat pat) {
                String name = compiler.getTypeResolver().extractParameterName(pat);
                GenericTypeInfo.ElementType type = compiler.getTypeResolver().extractParameterElementType(pat);
                typeInfo.addField(name, new FieldInfo(JvmNameUtils.encode(name), type.type(), false, Optional.empty(),
                        MemberAccess.of(property.getAccessibility()), property.isReadonly(), type.genericTypeInfo(),
                        null, findInheritedField(property, typeInfo, name, type.type())));
            }
        }
    }

    private void collectConstructors(ClassInfo classInfo) throws Swc4jByteCodeCompilerException {
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, classInfo.typeInfo.getInternalName());
        List<MethodInfo> constructors = new ArrayList<>();
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstConstructor constructor && constructor.getBody().isPresent()) {
                List<ISwc4jAstPat> pats = getConstructorPats(constructor);
                compiler.getVariableAnalyzer().inferParameterTypes(pats);
                collectParameterProperties(classInfo.typeInfo, constructor);
                constructors.addAll(MethodSignatureUtils.getSignatures(compiler, ConstantJavaMethod.METHOD_INIT, pats,
                        compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(ConstantJavaType.ABBR_VOID),
                        false, false, MemberAccess.of(constructor.getAccessibility()), false, Optional.empty(),
                        Optional.empty()));
            }
        }
        if (constructors.isEmpty()) {
            for (MethodInfo superConstructor : compiler.getMemberResolver().getConstructors(superClass)) {
                if (superConstructor.access() != MemberAccess.PRIVATE) {
                    constructors.add(new MethodInfo(
                            ConstantJavaMethod.METHOD_INIT, superConstructor.descriptor(), ConstantJavaType.ABBR_VOID,
                            false, superConstructor.isVarArgs(), false, MemberAccess.PUBLIC,
                            superConstructor.signature()));
                }
            }
        }
        for (MethodInfo constructor : constructors) {
            classInfo.typeInfo.addMethod(ConstantJavaMethod.METHOD_INIT, constructor);
        }
    }

    private void collectField(ClassFieldInfo field) throws Swc4jByteCodeCompilerException {
        FieldInfo fieldInfo = field.fieldInfo;
        JavaTypeInfo typeInfo = field.classInfo.typeInfo;
        GenericTypeInfo.ElementType type = field.isAnnotated()
                ? compiler.getTypeResolver().toValueType(field.annotation)
                : compiler.getTypeResolver().inferDeclaredType(
                field.declaration, fieldInfo.initializer(), fieldInfo.isReadonly());
        if (field.optional) {
            type = compiler.getTypeResolver().toOptionalType(type);
        }
        String descriptor = type.type();
        MemberResolver.ResolvedField inheritedField = fieldInfo.isStatic() || fieldInfo.access() == MemberAccess.PRIVATE
                ? null : findDeclaredField(typeInfo, field.name);
        if (!field.isAnnotated() && inheritedField != null && inheritedField.fieldInfo().descriptor() != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(descriptor))
                && TypeConversionUtils.isNumericPrimitive(
                TypeConversionUtils.getPrimitiveType(inheritedField.fieldInfo().descriptor()))) {
            // An inferred number has the type of the superclass, which adapts to it
            compiler.getMemory().getInferredTypes().widen(inheritedField.fieldInfo().declaration(),
                    inheritedField.fieldInfo().descriptor(), descriptor);
            descriptor = inheritedField.fieldInfo().descriptor();
        }
        typeInfo.addField(field.name, new FieldInfo(fieldInfo.name(), descriptor, fieldInfo.isStatic(),
                fieldInfo.initializer(), fieldInfo.access(), fieldInfo.isReadonly(), type.genericTypeInfo(),
                fieldInfo.declaration(), fieldInfo.isStatic() || fieldInfo.access() == MemberAccess.PRIVATE ? null
                : findInheritedField(field.declaration, typeInfo, field.name, descriptor)));
    }

    private void collectFields(ClassInfo classInfo, List<PendingMember> pendingMembers)
            throws Swc4jByteCodeCompilerException {
        Set<String> publicNames = new HashSet<>();
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                publicNames.add(getMemberName(classProp.getKey()));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                if (constructor.getBody().isEmpty()) {
                    if (classInfo.clazz.getBody().stream().noneMatch(other ->
                            other instanceof Swc4jAstConstructor implementation && implementation.getBody().isPresent())) {
                        throw getException(constructor, "A constructor requires an implementation");
                    }
                    if (constructor.getParams().stream().anyMatch(Swc4jAstTsParamProp.class::isInstance)) {
                        throw getException(constructor, "Only the constructor implementation can declare parameter properties");
                    }
                }
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        // Reserve the field before ordinary fields, even if its type depends on a later declaration.
                        String name = compiler.getTypeResolver().extractParameterName(pat);
                        if (name == null) {
                            throw getException(tsParamProp, "A parameter property requires an identifier");
                        }
                        publicNames.add(name);
                        checkDuplicateField(tsParamProp, classInfo.typeInfo, name);
                        classInfo.typeInfo.addField(name, new FieldInfo(JvmNameUtils.encode(name), null, false,
                                Optional.empty(), MemberAccess.of(tsParamProp.getAccessibility()),
                                tsParamProp.isReadonly(), null, null, null));
                    }
                }
            }
        }
        JavaTypeInfo typeInfo = classInfo.typeInfo;
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                String name = getMemberName(classProp.getKey());
                checkDuplicateField(classProp, typeInfo, name);
                if (classProp.isAbstract()) {
                    deferIfPending(classInfo, pendingMembers, classProp, List.of(name),
                            () -> collectAbstractProperty(classInfo, classProp, name));
                    continue;
                }
                addField(classInfo, pendingMembers, classProp, name, JvmNameUtils.encode(name), classProp.getTypeAnn(),
                        classProp.getValue(), classProp.isStatic(), classProp.isOptional(),
                        MemberAccess.of(classProp.getAccessibility()), classProp.isReadonly());
            } else if (member instanceof Swc4jAstPrivateProp privateProp) {
                String name = privateProp.getKey().getName();
                checkDuplicateField(privateProp, typeInfo, MemberResolver.getPrivateName(name));
                addField(classInfo, pendingMembers, privateProp, MemberResolver.getPrivateName(name),
                        getJvmName(name, publicNames), privateProp.getTypeAnn(), privateProp.getValue(),
                        privateProp.isStatic(), privateProp.isOptional(), MemberAccess.PRIVATE, privateProp.isReadonly());
            } else if (member instanceof Swc4jAstTsIndexSignature indexSignature) {
                if (indexSignature.isStatic() || !(indexSignature.getParams().get(0) instanceof ISwc4jAstPat pat)) {
                    throw getException(member, "Static index signatures are not supported");
                }
                deferIfPending(classInfo, pendingMembers, indexSignature, List.of(JavaTypeInfo.INDEX_PROPERTY),
                        () -> typeInfo.setIndexTypeInfo(GenericTypeInfo.ofRecord(
                                compiler.getTypeResolver().extractParameterType(pat),
                                compiler.getTypeResolver().toValueType(indexSignature.getTypeAnn()))));
            } else if (member instanceof Swc4jAstAutoAccessor) {
                throw getException(member, "Auto accessors are not supported. Declare a field or a getter and a setter");
            }
        }
    }

    /**
     * Collect the fields of a superclass before the ones of its subclasses.
     */
    private void collectFieldsInOrder(
            ClassInfo classInfo, Map<String, ClassInfo> pendingClasses, List<PendingMember> pendingMembers)
            throws Swc4jByteCodeCompilerException {
        if (pendingClasses.remove(classInfo.typeInfo.getInternalName()) == null) {
            return;
        }
        ClassInfo superClassInfo = pendingClasses.get(
                ClassHierarchyUtils.getSuperClass(compiler, classInfo.typeInfo.getInternalName()));
        if (superClassInfo != null) {
            collectFieldsInOrder(superClassInfo, pendingClasses, pendingMembers);
        }
        inClass(classInfo, () -> collectFields(classInfo, pendingMembers));
    }

    private void collectMembers(List<ClassInfo> classInfos, List<PendingMember> pendingMembers)
            throws Swc4jByteCodeCompilerException {
        // The declaration of a parent can follow
        classInfos.stream().filter(info -> info.typeInfo.getTypeParams().isEmpty())
                .forEach(classInfo -> classInfo.clazz.getTypeParams().ifPresent(
                typeParams -> classInfo.typeInfo.getTypeParams().addAll(typeParams.getParams())));
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> collectParents(classInfo, pendingMembers));
        }
        for (ClassInfo classInfo : classInfos) {
            ClassHierarchyUtils.checkHierarchy(compiler, classInfo.clazz, classInfo.typeInfo);
        }
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> accessorNameResolver.addClass(classInfo.typeInfo, classInfo.clazz));
        }
        Map<String, ClassInfo> pendingFields = new LinkedHashMap<>();
        for (ClassInfo classInfo : classInfos) {
            pendingFields.put(classInfo.typeInfo.getInternalName(), classInfo);
        }
        for (ClassInfo classInfo : classInfos) {
            collectFieldsInOrder(classInfo, pendingFields, pendingMembers);
        }
        for (ClassInfo classInfo : classInfos) {
            pendingMembers.add(new DeferredMember(classInfo, classInfo.clazz, List.of(ConstantJavaMethod.METHOD_INIT),
                    () -> collectConstructors(classInfo)));
        }
        for (ClassInfo classInfo : classInfos) {
            Set<String> publicNames = getMethodNames(classInfo.clazz);
            for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod) {
                    String name = getMemberName(classMethod.getKey());
                    if (classMethod.isAbstract() && !classInfo.clazz.isAbstract()) {
                        throw getException(classMethod, "Only an abstract class can have the abstract method " + name);
                    }
                    inClass(classInfo, () -> classInfo.typeInfo.setJvmName(classMethod, classMethod.isStatic()
                            ? JvmNameUtils.encode(name) : accessorNameResolver.getMethodName(classInfo.typeInfo, name,
                            classMethod.getFunction().getParams().stream().map(Swc4jAstParam::getPat).toList())));
                    ClassMethodInfo method = new ClassMethodInfo(classInfo, classMethod.getFunction(), name,
                            classInfo.typeInfo.getJvmName(classMethod),
                            classMethod.isStatic(), classMethod.isAbstract(),
                            MemberAccess.of(classMethod.getAccessibility()), classMethod.getKind());
                    checkAccessorParameters(classMethod, method);
                    checkDuplicateMember(classMethod, method);
                    pendingMembers.add(method);
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod) {
                    String name = privateMethod.getKey().getName();
                    ClassMethodInfo method = new ClassMethodInfo(classInfo, privateMethod.getFunction(),
                            MemberResolver.getPrivateName(name), getJvmName(name, publicNames),
                            privateMethod.isStatic(), privateMethod.isAbstract(), MemberAccess.PRIVATE,
                            privateMethod.getKind());
                    checkAccessorParameters(privateMethod, method);
                    checkDuplicateMember(privateMethod, method);
                    pendingMembers.add(method);
                }
            }
        }
        // The field placeholders and the actual pending method list now take over.
        classInfos.forEach(info -> info.typeInfo.setPendingDeclarations(false));
        pendingMembers.stream().filter(member -> member instanceof ClassMethodInfo method && method.classInfo.clazz == null)
                .forEach(member -> member.classInfo().typeInfo.getPendingMethods().clear());
        // Preserve source order even when a signature has to wait for a later declaration.
        for (PendingMember member : pendingMembers) {
            if (member instanceof ClassMethodInfo method && method.function.getBody().isEmpty() && !method.isAbstract) {
                method.classInfo.typeInfo.getDeclaredOverloads()
                        .computeIfAbsent(method.name, key -> new LinkedHashMap<>()).put(method.function, List.of());
            }
        }
        collectPendingMembers(pendingMembers);
        for (ClassInfo classInfo : classInfos) {
            HeritageUtils.checkAncestors(compiler, classInfo.clazz, classInfo.typeInfo, new HashMap<>(), Map.of());
        }
    }

    /**
     * Collect the signatures of a method.
     */
    private void collectMethod(ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.pushTypeParameterScope(
                method.function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null));
        inferNumericDefaults(method);
        method.function.getBody().ifPresent(body -> context.setSharedDeclarations(
                BindingAnalyzer.findSharedDeclarations(method.function.getParams(), body)));
        compiler.getVariableAnalyzer().analyzeParameters(method.function);
        ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver()
                .analyzeReturnType(method.function, method.function.getBody().orElse(null));
        List<ISwc4jAstPat> pats = method.function.getParams().stream().map(Swc4jAstParam::getPat).toList();
        String jvmName = method.jvmName;
        if (method.kind == Swc4jAstMethodKind.Getter) {
            jvmName = accessorNameResolver.getName(method.classInfo.typeInfo, method.name,
                    JvmNameUtils.getGetterName(method.name, returnTypeInfo.type() == ReturnType.BOOLEAN), true);
        } else if (method.kind == Swc4jAstMethodKind.Setter) {
            jvmName = accessorNameResolver.getName(
                    method.classInfo.typeInfo, method.name, JvmNameUtils.getSetterName(method.name), false);
            returnTypeInfo = compiler.getTypeResolver().createReturnTypeInfoFromDescriptor(ConstantJavaType.ABBR_VOID);
        }
        returnTypes.put(method.function, returnTypeInfo);
        List<MethodInfo> methodInfos = MethodSignatureUtils.getSignatures(
                compiler, jvmName, pats, returnTypeInfo, method.isStatic, method.isAbstract, method.access,
                !method.isStatic && isReturningThis(method.function), method.function.getTypeParams(),
                method.function.getReturnType());
        JavaTypeInfo typeInfo = method.classInfo.typeInfo;
        if (method.function.getBody().isEmpty() && !method.isAbstract) {
            typeInfo.getDeclaredOverloads().get(method.name).put(method.function, methodInfos);
            if (collectedMethodInfos.put(method, methodInfos) == null) {
                typeInfo.getPendingMethods().remove(method.name);
            }
            return;
        }
        String key = method.name;
        if (method.kind != Swc4jAstMethodKind.Method) {
            boolean isGetter = method.kind == Swc4jAstMethodKind.Getter;
            typeInfo.addProperty(method.name,
                    new PropertyInfo(isGetter ? methodInfos.get(0) : null, isGetter ? null : methodInfos.get(0)));
            // Java code and interfaces use the accessors as methods
            key = jvmName;
        }
        List<MethodInfo> overloads = typeInfo.getMethods().computeIfAbsent(key, name -> new ArrayList<>());
        List<MethodInfo> oldMethodInfos = collectedMethodInfos.put(method, methodInfos);
        if (oldMethodInfos != null) {
            // The type of the result was inferred again
            if (overloads.containsAll(oldMethodInfos)) {
                for (int i = 0; i < oldMethodInfos.size(); i++) {
                    overloads.set(overloads.indexOf(oldMethodInfos.get(i)), methodInfos.get(i));
                }
            } else {
                typeInfo.getMethods().values().forEach(otherMethodInfos -> otherMethodInfos.removeAll(oldMethodInfos));
                overloads.addAll(methodInfos);
            }
            return;
        }
        typeInfo.getPendingMethods().remove(method.name);
        // The declared method is added before the overloads for its default arguments
        overloads.add(declaredCounts.merge(typeInfo.getInternalName() + "." + key, 1, Integer::sum) - 1,
                methodInfos.get(0));
        overloads.addAll(methodInfos.subList(1, methodInfos.size()));
    }

    /**
     * An implemented signature can require a fractional parameter even when its default is an integer literal.
     * Without an unambiguous signature, infer the type of the initializer as for a local variable.
     */
    private void inferNumericDefaults(ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo owner = method.classInfo.typeInfo;
        if (method.isStatic || method.kind != Swc4jAstMethodKind.Method || owner.getParentTypeInfos().isEmpty()) {
            return;
        }
        List<ISwc4jAstPat> params = method.function.getParams().stream().map(Swc4jAstParam::getPat).toList();
        List<GenericTypeInfo.ElementType> defaults = null;
        MemberResolver resolver = compiler.getMemberResolver();
        var receiver = new GenericTypeInfo.ElementType("L" + owner.getInternalName() + ";", null);
        for (int i = 0; i < params.size(); i++) {
            if (!(params.get(i) instanceof Swc4jAstAssignPat pat)
                    || compiler.getTypeResolver().getTypeAnn(pat.getLeft()).isPresent()) {
                continue;
            }
            if (defaults == null) {
                defaults = compiler.getVariableAnalyzer().inferParameterTypes(params);
            }
            String source = TypeConversionUtils.getPrimitiveType(defaults.get(i).type());
            if (!TypeConversionUtils.isNumericPrimitive(source)) {
                continue;
            }
            Set<String> types = new HashSet<>();
            for (JavaTypeInfo parent : owner.getParentTypeInfos()) {
                resolver.checkPendingMember(parent.getInternalName(), method.name);
                for (var candidate : resolver.getMethods(parent.getInternalName(), method.name)) {
                    MethodInfo info = candidate.methodInfo();
                    List<String> descriptors = ScoreUtils.parseParameterDescriptors(info.descriptor());
                    if (info.isStatic() || info.isDefaultOverload() || info.access() == MemberAccess.PRIVATE
                            || descriptors.size() != params.size()) {
                        continue;
                    }
                    var parameter = new GenericTypeInfo.ElementType(descriptors.get(i),
                            info.signature().getParameterTypeInfo(i)).substitute(resolver.getTypeArguments(receiver, candidate.owner()));
                    types.add(TypeConversionUtils.getPrimitiveType(parameter.type()));
                }
            }
            if (types.size() == 1) {
                String type = types.iterator().next();
                if (TypeConversionUtils.isNumericPrimitive(type) && resolver.isConvertible(source, type)) {
                    compiler.getMemory().getDefaultTypes().put(pat, new GenericTypeInfo.ElementType(type, null));
                }
            }
        }
    }

    private void collectParents(ClassInfo classInfo, List<PendingMember> pendingMembers) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = classInfo.typeInfo;
        typeInfo.setAbstract(classInfo.clazz.isAbstract());
        if (classInfo.clazz.getSuperClass().isPresent()) {
            ISwc4jAstExpr superClassExpr = classInfo.clazz.getSuperClass().get();
            JavaTypeInfo superTypeInfo = resolveParentTypeInfo(superClassExpr);
            if (superTypeInfo.isInterface()) {
                throw getException(superClassExpr, "Class " + typeInfo.getAlias()
                        + " cannot extend the interface " + superTypeInfo.getAlias() + ". Use implements");
            }
            Class<?> clazz = superTypeInfo.isDeclaredInTypeScript() ? null : compiler.getMemory().getClassResolver()
                    .resolveOrNull(superTypeInfo.getInternalName().replace('/', '.'));
            if (superTypeInfo.isEnum()
                    || clazz != null && (Modifier.isFinal(clazz.getModifiers()) || clazz.isSealed())) {
                throw getException(superClassExpr, "Class " + typeInfo.getAlias()
                        + " cannot extend the final class " + superTypeInfo.getInternalName().replace('/', '.'));
            }
            typeInfo.addParentTypeInfo(superTypeInfo);
            HeritageUtils.checkTypeArguments(compiler, superClassExpr, superTypeInfo, classInfo.clazz.getSuperTypeParams()
                    .map(Swc4jAstTsTypeParamInstantiation::getParams).orElse(List.of()));
            deferIfPending(classInfo, pendingMembers, superClassExpr, List.of(superTypeInfo.getInternalName()),
                    () -> typeInfo.setParentTypeArguments(superTypeInfo.getInternalName(),
                            HeritageUtils.complete(compiler, superClassExpr, superTypeInfo,
                                    compiler.getTypeResolver().toTypeArguments(classInfo.clazz.getSuperTypeParams()))));
        }
        for (Swc4jAstTsExprWithTypeArgs implementsExpr : classInfo.clazz.getImplements()) {
            JavaTypeInfo interfaceTypeInfo = resolveParentTypeInfo(implementsExpr.getExpr());
            if (!interfaceTypeInfo.isInterface()) {
                throw getException(implementsExpr, "Class " + typeInfo.getAlias() + " cannot implement "
                        + interfaceTypeInfo.getAlias() + ", because it is not an interface");
            }
            HeritageUtils.registerInterface(compiler, typeInfo, implementsExpr, interfaceTypeInfo);
            deferIfPending(classInfo, pendingMembers, implementsExpr, List.of(interfaceTypeInfo.getInternalName()),
                    () -> HeritageUtils.setInterfaceArguments(compiler, typeInfo, implementsExpr, interfaceTypeInfo));
        }
    }

    private boolean collectPendingMember(
            PendingMember member, Map<PendingMember, Swc4jByteCodeCompilerException> errors) {
        errors.remove(member);
        boolean[] collected = {true};
        try {
            if (member instanceof InterfaceInfo info) {
                return compiler.getTsInterfaceCollector().collectPending(info.pending);
            }
            inClass(member.classInfo(), () -> {
                // A member does not see the local variables of another one
                CompilationContext outerContext = compiler.getMemory().getCompilationContext();
                CompilationContext context = compiler.getMemory().pushCompilationContext(member.isStatic());
                try {
                    context.enterClass(member.classInfo().typeInfo.getInternalName(), member.isStatic());
                    context.inheritTypeParameters(outerContext);
                    if (!member.isStatic()) {
                        member.classInfo().typeInfo.getCapturedVariables().forEach(
                                captured -> context.getCapturedVariables().put(captured.name(), captured));
                    }
                    if (member instanceof DeferredMember deferred) {
                        deferred.action.run();
                        deferred.names.forEach(deferred.classInfo.typeInfo.getPendingMethods()::remove);
                    } else if (member instanceof ClassMethodInfo method) {
                        collectMethod(method);
                    } else if (member instanceof ClassFieldInfo field) {
                        collectField(field);
                    } else {
                        collectVariable((VariableInfo) member);
                    }
                } catch (PendingTypeException e) {
                    // The type depends on a member that is not collected yet
                    collected[0] = false;
                } finally {
                    compiler.getMemory().popCompilationContext();
                }
            });
        } catch (Swc4jByteCodeCompilerException e) {
            errors.put(member, e);
            return false;
        }
        return collected[0];
    }

    /** Resolving one signature can unblock another even when the interface itself is still incomplete. */
    private static int countPendingMembers(List<PendingMember> members) {
        return members.stream().mapToInt(member ->
                member instanceof InterfaceInfo info ? 1 + info.pending.remaining() : 1).sum();
    }

    /**
     * Collect the members whose types can depend on each other. The members with a type annotation come first. The type of
     * a recursive function is inferred without its recursive results first, and then until it does not change any more.
     */
    private void collectPendingMembers(List<PendingMember> members) throws Swc4jByteCodeCompilerException {
        for (PendingMember member : members) {
            if (member instanceof ClassMethodInfo method) {
                method.classInfo.typeInfo.getPendingMethods().add(method.name);
            } else if (member instanceof DeferredMember deferred) {
                deferred.classInfo.typeInfo.getPendingMethods().addAll(deferred.names);
            }
        }
        List<PendingMember> pendingMembers = new ArrayList<>(members);
        List<PendingMember> inferredMembers = members.stream().filter(member -> !member.isAnnotated()).toList();
        Map<PendingMember, Swc4jByteCodeCompilerException> errors = new IdentityHashMap<>();
        TypeResolver typeResolver = compiler.getTypeResolver();
        typeResolver.resetPendingTypes();
        for (boolean isAnnotated : new boolean[]{true, false}) {
            int pendingCount = countPendingMembers(pendingMembers);
            int previousCount;
            do {
                previousCount = pendingCount;
                pendingMembers.removeIf(member ->
                        (!isAnnotated || member.isAnnotated()) && collectPendingMember(member, errors));
                pendingCount = countPendingMembers(pendingMembers);
            } while (pendingCount < previousCount);
        }
        if (!pendingMembers.isEmpty()) {
            PendingMember member = pendingMembers.stream().filter(errors::containsKey).findFirst()
                    .orElse(pendingMembers.get(0));
            if (errors.containsKey(member)) {
                throw errors.get(member);
            }
            throw getException(member.getAst(), member instanceof ClassMethodInfo method
                    ? "The type of the result of " + method.name + " cannot be inferred, because it always depends on "
                    + "the function itself. Add a type annotation"
                    : "The type of the variable " + member.name() + " cannot be inferred. Add a type annotation");
        }
        // The types that depend on a recursive call were inferred without it
        boolean isChanged = typeResolver.hasPendingTypes();
        for (int i = 0; isChanged && i < MAX_INFERENCE_PASSES; i++) {
            isChanged = false;
            for (PendingMember member : inferredMembers) {
                Object type = getMemberType(member);
                if (!collectPendingMember(member, errors)) {
                    throw errors.getOrDefault(member, getException(member.getAst(),
                            "The type of " + member.name() + " cannot be inferred. Add a type annotation"));
                }
                isChanged |= !type.equals(getMemberType(member));
            }
        }
    }

    private void collectVariable(VariableInfo variable) throws Swc4jByteCodeCompilerException {
        Swc4jAstVarDeclarator declarator = variable.declarator;
        Swc4jAstBindingIdent bindingIdent = (Swc4jAstBindingIdent) declarator.getName();
        String name = bindingIdent.getId().getSym();
        boolean isConst = variable.varDecl.getKind() == Swc4jAstVarDeclKind.Const;
        GenericTypeInfo.ElementType type =
                compiler.getTypeResolver().extractElementType(bindingIdent, declarator.getInit(), isConst);
        variable.classInfo.typeInfo.addField(name, new FieldInfo(name, type.type(), true, declarator.getInit(),
                MemberAccess.PUBLIC, isConst, type.genericTypeInfo(),
                isConst || bindingIdent.getTypeAnn().isPresent() ? null : bindingIdent, null));
    }

    /**
     * Find the field of a superclass of the program that a member of a class overrides.
     */
    private MemberResolver.ResolvedField findDeclaredField(JavaTypeInfo typeInfo, String name) {
        for (String superClass = ClassHierarchyUtils.getSuperClass(compiler, typeInfo.getInternalName());
             superClass != null; superClass = ClassHierarchyUtils.getSuperClass(compiler, superClass)) {
            JavaTypeInfo superTypeInfo =
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(superClass);
            if (superTypeInfo == null || !superTypeInfo.isDeclaredInTypeScript()) {
                return null;
            }
            FieldInfo fieldInfo = superTypeInfo.getField(name);
            if (fieldInfo != null) {
                return fieldInfo.isStatic() || fieldInfo.access() == MemberAccess.PRIVATE
                        ? null : new MemberResolver.ResolvedField(superClass, fieldInfo);
            }
        }
        return null;
    }

    /**
     * Find the field of a superclass that a field declares again. An instance has one property for both of them.
     */
    private MemberResolver.ResolvedField findInheritedField(
            ISwc4jAst ast, JavaTypeInfo typeInfo, String name, String descriptor) throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedField field = findDeclaredField(typeInfo, name);
        if (field == null) {
            String superClass = ClassHierarchyUtils.getSuperClass(compiler, typeInfo.getInternalName());
            MemberResolver.ResolvedProperty property =
                    superClass == null ? null : compiler.getMemberResolver().findProperty(superClass, name);
            MethodInfo accessor = property == null || property.isInterface() ? null
                    : property.propertyInfo().getter() != null
                    ? property.propertyInfo().getter() : property.propertyInfo().setter();
            if (accessor != null && !accessor.isAbstract() && !accessor.isStatic()
                    && accessor.access() != MemberAccess.PRIVATE) {
                throw getException(ast, "The accessor " + name + " of " + property.owner().replace('/', '.')
                        + " cannot be overridden by a field in " + typeInfo.getAlias());
            }
            return null;
        }
        String inheritedDescriptor = field.fieldInfo().descriptor();
        if (inheritedDescriptor == null) {
            throw new PendingTypeException("the field " + name);
        }
        if (!inheritedDescriptor.equals(descriptor)) {
            compiler.getMemory().getInferredTypes().widen(field.fieldInfo().declaration(), inheritedDescriptor, descriptor);
            boolean isSubType = !TypeConversionUtils.isPrimitiveType(descriptor)
                    && !TypeConversionUtils.isPrimitiveType(inheritedDescriptor)
                    && ClassHierarchyUtils.isAssignable(compiler, descriptor, inheritedDescriptor);
            if (!isSubType && !inheritedDescriptor.equals(TypeConversionUtils.getWrapperType(descriptor))
                    && !isWidening(field.fieldInfo(), descriptor)) {
                throw getException(ast, "The type " + TypeConversionUtils.descriptorToTypeName(descriptor)
                        + " of the field " + name + " does not fit its type "
                        + TypeConversionUtils.descriptorToTypeName(inheritedDescriptor) + " in the superclass "
                        + field.owner().replace('/', '.'));
            }
        }
        JavaTypeInfo ownerTypeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(field.getStoredField().owner());
        // The constructor of the subclass sets the field, too
        ownerTypeInfo.addRedeclaredField(field.getStoredField().fieldInfo().name());
        return field;
    }

    /**
     * Get the result type that callers use for this method.
     *
     * @param function the declaration
     * @return the collected type or null for a function generated outside collection
     */
    public ReturnTypeInfo getReturnType(Swc4jAstFunction function) {
        return returnTypes.get(function);
    }

    private List<ISwc4jAstPat> getConstructorPats(Swc4jAstConstructor constructor) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> pats = new ArrayList<>();
        for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
            pats.add(CodeGeneratorUtils.getConstructorPat(compiler, param));
        }
        return pats;
    }

    private Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private String getMemberName(ISwc4jAstPropName propName) throws Swc4jByteCodeCompilerException {
        String name = AstUtils.extractPropertyName(compiler, propName);
        if (name == null) {
            throw getException(propName, "The name of a class member has to be a constant: "
                    + AstUtils.getSourceText(compiler, propName));
        }
        return name;
    }

    private Object getMemberType(PendingMember member) {
        JavaTypeInfo typeInfo = member.classInfo().typeInfo;
        if (member instanceof ClassMethodInfo method) {
            return collectedMethodInfos.get(method).stream().map(MethodInfo::getReturnElementType).toList();
        }
        FieldInfo fieldInfo = typeInfo.getField(member.name());
        return List.of(fieldInfo.descriptor(), Optional.ofNullable(fieldInfo.genericTypeInfo()));
    }

    private void inClass(ClassInfo classInfo, Action action) throws Swc4jByteCodeCompilerException {
        var memory = compiler.getMemory();
        CompilationContext context = memory.getCompilationContext();
        TypeParameterScope typeParameterScope = classInfo.clazz == null ? null
                : classInfo.clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        memory.getScopedPackage().enterPackage(classInfo.packageName);
        context.pushTypeParameterScope(typeParameterScope);
        context.pushClass(classInfo.typeInfo.getInternalName());
        if (classInfo.localName != null) {
            memory.getScopedJavaTypeRegistry().enterLocalType(classInfo.localName, classInfo.typeInfo);
        }
        try {
            action.run();
        } finally {
            if (classInfo.localName != null) {
                memory.getScopedJavaTypeRegistry().exitLocalType();
            }
            context.popClass();
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            memory.getScopedPackage().exitScope();
        }
    }

    /**
     * Is the inferred type of a number of the superclass adapted to the declaration in the subclass, or the other way
     * round.
     */
    private boolean isWidening(FieldInfo inheritedField, String descriptor) {
        return inheritedField.declaration() != null
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(descriptor))
                && TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(inheritedField.descriptor()));
    }

    /**
     * Register a class expression, which is used at the same place.
     *
     * @param clazz        the class
     * @param localName    the name that is only known inside the class, or null
     * @param packageName  the current package
     * @param internalName the internal name of the class
     * @return the type info of the class
     * @throws Swc4jByteCodeCompilerException if the type of a member cannot be resolved or the class is not valid
     */
    public JavaTypeInfo registerClassExpr(
            Swc4jAstClass clazz,
            String localName,
            String packageName,
            String internalName,
            List<CapturedVariable> capturedVariables) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = new JavaTypeInfo(
                localName == null ? "class expression" : localName, packageName, internalName, JavaType.CLASS);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.getCapturedVariables().addAll(capturedVariables);
        var memory = compiler.getMemory();
        memory.getScopedJavaTypeRegistry().registerClass(internalName.replace('/', '.'), typeInfo);
        // The variables and the class around the expression are not visible inside
        CompilationContext outerContext = memory.getCompilationContext();
        memory.pushCompilationContext(true).inheritTypeParameters(outerContext);
        try {
            collectMembers(List.of(new ClassInfo(clazz, packageName, typeInfo, localName)), new ArrayList<>());
        } finally {
            memory.popCompilationContext();
        }
        return typeInfo;
    }

    /**
     * Register a class or an interface, so that all other declarations can refer to it. The members are not known
     * yet.
     *
     * @param declaration the declaration
     * @param name        the simple name
     * @param type        the type
     * @return the type info
     */
    public JavaTypeInfo registerType(DeclarationCollector.Declaration declaration, String name, JavaType type) {
        String qualifiedName = declaration.getQualifiedName(name);
        JavaTypeInfo typeInfo = new JavaTypeInfo(name, declaration.packageName(), qualifiedName.replace('.', '/'), type);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.setExported(declaration.isExported());
        compiler.getMemory().getScopedJavaTypeRegistry().registerClass(qualifiedName, typeInfo);
        return typeInfo;
    }

    private JavaTypeInfo resolveParentTypeInfo(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        String qualifiedName = AstUtils.extractQualifiedName(expr);
        if (qualifiedName == null) {
            throw getException(expr, "A superclass or an interface has to be a class name, but got: "
                    + AstUtils.getSourceText(compiler, expr));
        }
        return compiler.getTypeResolver().resolveClass(expr, qualifiedName);
    }

    @FunctionalInterface
    private interface Action {
        void run() throws Swc4jByteCodeCompilerException;
    }

    /**
     * A member whose type can depend on other members.
     */
    private sealed interface PendingMember permits ClassFieldInfo, ClassMethodInfo, DeferredMember, InterfaceInfo, VariableInfo {
        ClassInfo classInfo();

        ISwc4jAst getAst();

        boolean isAnnotated();

        boolean isStatic();

        String name();
    }

    /**
     * A class. The functions and the variables of a namespace are in a class without a declaration.
     */
    private record ClassInfo(Swc4jAstClass clazz, String packageName, JavaTypeInfo typeInfo, String localName) {
    }

    private record ClassFieldInfo(
            ClassInfo classInfo,
            String name,
            ISwc4jAst declaration,
            FieldInfo fieldInfo,
            Optional<Swc4jAstTsTypeAnn> annotation,
            boolean optional) implements PendingMember {
        @Override
        public ISwc4jAst getAst() {
            return declaration;
        }

        @Override
        public boolean isAnnotated() {
            return annotation.isPresent();
        }

        @Override
        public boolean isStatic() {
            return fieldInfo.isStatic();
        }
    }

    private record ClassMethodInfo(
            ClassInfo classInfo,
            Swc4jAstFunction function,
            String name,
            String jvmName,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access,
            Swc4jAstMethodKind kind) implements PendingMember {
        @Override
        public ISwc4jAst getAst() {
            return function;
        }

        @Override
        public boolean isAnnotated() {
            return function.getReturnType().isPresent() || kind == Swc4jAstMethodKind.Setter;
        }
    }

    private record DeferredMember(ClassInfo classInfo, ISwc4jAst ast, List<String> names, Action action)
            implements PendingMember {
        @Override
        public ISwc4jAst getAst() {
            return ast;
        }

        @Override
        public boolean isAnnotated() {
            return true;
        }

        @Override
        public boolean isStatic() {
            return false;
        }

        @Override
        public String name() {
            return names.get(0);
        }
    }

    private record InterfaceInfo(ClassInfo classInfo, TsInterfaceCollector.PendingInterface pending)
            implements PendingMember {
        @Override
        public ISwc4jAst getAst() {
            return pending.declaration().decl();
        }

        @Override
        public boolean isAnnotated() {
            return true;
        }

        @Override
        public boolean isStatic() {
            return false;
        }

        @Override
        public String name() {
            return classInfo.typeInfo.getAlias();
        }
    }

    private record VariableInfo(
            ClassInfo classInfo,
            Swc4jAstVarDecl varDecl,
            Swc4jAstVarDeclarator declarator) implements PendingMember {
        @Override
        public ISwc4jAst getAst() {
            return declarator;
        }

        @Override
        public boolean isAnnotated() {
            return ((Swc4jAstBindingIdent) declarator.getName()).getTypeAnn().isPresent();
        }

        @Override
        public boolean isStatic() {
            return true;
        }

        @Override
        public String name() {
            return ((Swc4jAstBindingIdent) declarator.getName()).getId().getSym();
        }
    }
}
